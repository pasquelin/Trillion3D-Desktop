//! The main world of a host with a conductor, and what its main track reads at its creation
//! (`docs/design/core.md` §3.7 step 8, amendment 29 point 1): the rate and the step mode of its
//! steps, as the registry resolved `frame.sim.*` once frozen; its types, those of the step and
//! of the publication of the frame and the resources of each module present, declared before
//! they are frozen (amendment 25 point 194); its rules, from `ecs.*` and the facts; the reader
//! its node 1 reads the budget and the bounds of a boundary by, in the copies of the world.

use t3dd_base::{EngineError, ModuleName, NanoDuration, Rate};
use t3dd_command::{BoundaryBudget, PlayLimits};
use t3dd_ecs::settings::{
    EcsApplySettings, EcsArchetypeSettings, EcsAuthoritySettings, EcsChangeSettings,
    EcsChunkSettings, EcsDeferredSettings, EcsEntitySettings, EcsEventsSettings, EcsLogSettings,
    EcsSettings,
};
use t3dd_ecs::{EcsError, EcsFacts, EcsRules, FrozenTypes, TypeRegistry, World};
use t3dd_frame::clock::SimStep;
use t3dd_frame::publish::DISPLAY_SET_TYPES;
use t3dd_frame::settings::FrameSimSettings;
use t3dd_frame::step::{BoundarySettingsReader, STEP_RESOURCES};
use t3dd_module::ModuleHost;
use t3dd_settings::fact_names::{MEMORY_ALLOWED_BYTES, MEMORY_RETURNS_TO_SYSTEM};
use t3dd_settings::{FactValue, SettingSetValue, SettingsRegistry};
use t3dd_topology::CpuTopology;

use crate::boot::error;
use crate::settings::boundary::BOUNDARY_READER;
use crate::settings::command::{CommandPlaySettings, CommandSettings};
use crate::settings::resolved;

/// The rate of the main track: `frame.sim.rate_hz`, as the frozen registry resolved it.
pub(crate) fn main_rate(registry: &SettingsRegistry) -> Rate {
    resolved::<FrameSimSettings>(registry, FrameSimSettings::DECL).rate_hz
}

/// The duration of one step at `rate`: the period of the frame workers.
pub(crate) fn step_period(rate: Rate) -> NanoDuration {
    NanoDuration(SimStep::of_rate(rate).duration_ns)
}

/// The types of the main world: those of the step and of its publication, then the resources of
/// each module present, in the order of the start, declared before the freeze of the types.
pub(crate) fn main_types(host: &ModuleHost) -> Result<FrozenTypes, EngineError> {
    let mut types = TypeRegistry::new();
    types.declare(&DISPLAY_SET_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    for (_, declarations) in host.declarations() {
        for set in declarations.resource_sets() {
            types.declare_resources(set);
        }
    }
    types
        .freeze()
        .map_err(|refused| match refused_module(host, &refused) {
            Some(module) => error::part(
                &format!(
                    "the types of the main world, the resources of the module {}",
                    module.0
                ),
                &refused,
            ),
            None => error::part("the types of the main world", &refused),
        })
}

/// The module present whose sets of resources hold the type `refused` names, if one does: a
/// resource outside the domain of its module is refused at the freeze by its stable name alone.
/// Read on a refusal only.
fn refused_module(host: &ModuleHost, refused: &EcsError) -> Option<ModuleName> {
    let EcsError::DeclarationRefused { ty, .. } = refused else {
        return None;
    };
    host.declarations()
        .find(|(_, declarations)| {
            declarations.resource_sets().iter().any(|set| {
                set.module == *ty
                    || set
                        .resources
                        .iter()
                        .map(|decl| decl.desc.stable_name)
                        .chain(set.events.iter().map(|decl| decl.desc.stable_name))
                        .any(|name| name == *ty)
            })
        })
        .map(|(module, _)| module)
}

/// The settings `ecs.*` of the world, as the registry resolved them.
fn ecs_settings(registry: &SettingsRegistry) -> EcsSettings {
    EcsSettings {
        chunk: resolved::<EcsChunkSettings>(registry, EcsChunkSettings::DECL),
        entity: resolved::<EcsEntitySettings>(registry, EcsEntitySettings::DECL),
        apply: resolved::<EcsApplySettings>(registry, EcsApplySettings::DECL),
        log: resolved::<EcsLogSettings>(registry, EcsLogSettings::DECL),
        archetype: resolved::<EcsArchetypeSettings>(registry, EcsArchetypeSettings::DECL),
        events: resolved::<EcsEventsSettings>(registry, EcsEventsSettings::DECL),
        authority: resolved::<EcsAuthoritySettings>(registry, EcsAuthoritySettings::DECL),
        deferred: resolved::<EcsDeferredSettings>(registry, EcsDeferredSettings::DECL),
        change: resolved::<EcsChangeSettings>(registry, EcsChangeSettings::DECL),
    }
}

/// What the rules of the main world read of the machine and of the frame, at the start.
pub(crate) struct WorldFacts<'a> {
    /// The topology of the cores the scheduler started on.
    pub(crate) topology: &'a CpuTopology,
    /// The memory budget of the engine (`memory.budget_bytes`), resolved.
    pub(crate) memory_budget_bytes: u64,
    /// The rate of the main track.
    pub(crate) rate: Rate,
}

/// The rules the main world is made with: `ecs.*` resolved, on the facts of the machine.
pub(crate) fn main_rules(registry: &SettingsRegistry, facts: &WorldFacts<'_>) -> EcsRules {
    let sim = resolved::<FrameSimSettings>(registry, FrameSimSettings::DECL);
    let machine = registry.facts();
    let allowed_bytes = match machine.get(MEMORY_ALLOWED_BYTES) {
        FactValue::Unsigned(bytes) => *bytes,
        _ => facts.memory_budget_bytes,
    };
    let returns_to_system = !matches!(
        machine.get(MEMORY_RETURNS_TO_SYSTEM),
        FactValue::Bool(false)
    );
    let l1d_bytes = facts
        .topology
        .levels()
        .iter()
        .map(|level| level.l1d_bytes)
        .filter(|bytes| *bytes > 0)
        .min();
    let ecs = EcsFacts {
        l1d_bytes,
        page_bytes: facts.topology.page_bytes(),
        allowed_bytes,
        returns_to_system,
        memory_budget_bytes: facts.memory_budget_bytes,
        max_backlog_ticks: sim.max_backlog_ticks.unwrap_or(sim.backlog_lots),
        step_nanos: SimStep::of_rate(facts.rate).duration_ns,
    };
    EcsRules::from_settings(&ecs_settings(registry), ecs)
}

/// The main world, made with `types` and `rules`.
pub(crate) fn main_world(types: &FrozenTypes, rules: &EcsRules) -> Result<World, EngineError> {
    World::new(types, rules).map_err(|refused| error::part("the main world", &refused))
}

/// The reader node 1 of the steps of a track reads the budget and the bounds of its boundary
/// by: the reader of the facade, on the copies of `command.*` and `command.play.*` the world
/// holds, their declared defaults where it holds none.
pub(crate) const MAIN_BOUNDARY: BoundarySettingsReader = BoundarySettingsReader {
    budget_set: CommandSettings::DECL,
    limits_set: CommandPlaySettings::DECL,
    read: boundary_in_world,
};

/// The budget and the bounds of a boundary of a track at `rate`, read in the copies of `world`.
fn boundary_in_world(world: &World, rate: Rate) -> (BoundaryBudget, PlayLimits) {
    let declared_budget = CommandSettings::default();
    let declared_play = CommandPlaySettings::default();
    let mut read = None;
    let _ = world.with_settings(CommandSettings::DECL, &mut |budget, _| {
        read = Some(in_play_copy(world, budget, &declared_play, rate));
    });
    read.unwrap_or_else(|| in_play_copy(world, &declared_budget, &declared_play, rate))
}

/// The budget of `budget` and the bounds of the copy of `command.play.*` in `world`, else of
/// `declared`.
fn in_play_copy(
    world: &World,
    budget: &dyn SettingSetValue,
    declared: &CommandPlaySettings,
    rate: Rate,
) -> (BoundaryBudget, PlayLimits) {
    let mut read = None;
    let _ = world.with_settings(CommandPlaySettings::DECL, &mut |play, _| {
        read = Some((BOUNDARY_READER.read)(budget, play, rate));
    });
    read.unwrap_or_else(|| (BOUNDARY_READER.read)(budget, declared, rate))
}
