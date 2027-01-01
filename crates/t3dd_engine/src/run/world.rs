//! The main world of a host with a conductor, and what its main track reads at its creation
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` §3.7 step 8): the rate and the step mode of its
//! steps, as the registry resolved `frame.sim.*` once frozen; its types, those of the step and
//! of the publication of the frame and the components and the resources of each module present,
//! declared before they are frozen; its rules, from `ecs.*` and the
//! facts; the reader its node 1 reads the budget and the bounds of a boundary by, in the copies
//! of the world.

use t3dd_base::{EngineError, ModuleName, NanoDuration, Rate, SessionSeed};
use t3dd_command::{BoundaryBudget, PlayLimits};
use t3dd_ecs::settings::{
    EcsApplySettings, EcsArchetypeSettings, EcsAuthoritySettings, EcsChangeSettings,
    EcsChunkSettings, EcsDeferredSettings, EcsEntitySettings, EcsEventsSettings, EcsLogSettings,
    EcsSettings,
};
use t3dd_ecs::{EcsError, EcsFacts, EcsRules, FrozenTypes, TypeRegistry, World, WorldSeed};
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
use crate::settings::{by_rule, resolved};

/// The rate of the main track: `frame.sim.rate_hz`, as the frozen registry resolved it.
pub(crate) fn main_rate(registry: &SettingsRegistry) -> Rate {
    resolved::<FrameSimSettings>(registry, FrameSimSettings::DECL).rate_hz
}

/// The duration of one step at `rate`: the period of the frame workers.
pub(crate) fn step_period(rate: Rate) -> NanoDuration {
    NanoDuration(SimStep::of_rate(rate).duration_ns)
}

/// The declarations of the types of the world, made once by this one function: those of the
/// step and of its publication, then the components and the resources of each module present of
/// `host`, switched on or not, in the order of the start. What the keys of the setting of the
/// links are made of before the freeze of the settings, what a host with a conductor publishes
/// with the registry of the commands for `world.types.reload`, and what `main_types` freezes
/// for its main world (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md).
pub(crate) fn world_declarations(host: Option<&ModuleHost>) -> TypeRegistry {
    let mut types = TypeRegistry::new();
    types.declare(&DISPLAY_SET_TYPES);
    types.declare_resources(&STEP_RESOURCES);
    if let Some(host) = host {
        host.declare_types(&mut types);
    }
    types
}

/// The types of the main world: `declared`, the declarations `world_declarations` made of the
/// modules of `host`, frozen. Off the frame, once, where the facade publishes them; `host` is
/// read only on a refusal, to name the module whose types are refused.
pub(crate) fn main_types(
    declared: &TypeRegistry,
    host: &ModuleHost,
) -> Result<FrozenTypes, EngineError> {
    declared
        .freeze()
        .map_err(|refused| match refused_module(host, &refused) {
            Some(module) => error::part(
                &format!(
                    "the types of the main world, the components or the resources of the module {}",
                    module.0
                ),
                &refused,
            ),
            None => error::part("the types of the main world", &refused),
        })
}

/// The module present whose sets of components or of resources hold the type `refused` names,
/// or come from the module of a declaration given the description of another type, if one
/// does: a type outside the domain of its module, or one of the interface declared predicted, is
/// refused at the freeze by its stable name alone. The other refusals of the freeze name their
/// modules themselves. Read on a refusal only.
fn refused_module(host: &ModuleHost, refused: &EcsError) -> Option<ModuleName> {
    let ty = match refused {
        EcsError::DeclarationRefused { ty, .. } | EcsError::UiTypePredicted { ty } => ty,
        // The stable name of a borrowed description is that of another type: the module
        // of the declaration alone finds the module present.
        EcsError::DescriptionOfAnotherType { module, .. } => module,
        _ => return None,
    };
    host.declarations()
        .find(|(_, declarations)| {
            declarations.component_sets().iter().any(|set| {
                set.module == *ty
                    || set
                        .components
                        .iter()
                        .any(|decl| decl.desc.stable_name == *ty)
            }) || declarations.resource_sets().iter().any(|set| {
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

/// The rules the main world is made with: `ecs.*` resolved, on the facts of the machine; the
/// size of a chunk said to come from its rule when the registry says so.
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
    let rules = EcsRules::from_settings(&ecs_settings(registry), ecs);
    if by_rule(registry, EcsChunkSettings::TARGET_BYTES_NAME) {
        rules.chunk_size_by_rule()
    } else {
        rules
    }
}

/// The seed of the world of rank `rank` among those the session of seed `session` made, the main
/// world of rank 0: the same at each replay of the session, and another for each world
/// (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md`).
/// The draws of the world mix its 128 bits, so the two words stay as they are.
pub(crate) const fn world_seed(session: SessionSeed, rank: u64) -> WorldSeed {
    WorldSeed([rank, session.0])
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

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{
        EngineError, HostKind, HostProfile, HostSet, ModuleName, MonotonicClock, NameKey, TrackId,
    };
    use t3dd_ecs::settings::EcsChunkSettings;
    use t3dd_ecs::test_support::test_rules;
    use t3dd_ecs::{Component, ComponentDecl, ComponentSet, EcsRules, TypeRegistry, World};
    use t3dd_module::test_support::host_values;
    use t3dd_module::{
        ModuleDeclarations, ModuleDefinition, ModuleHost, PrepareContext, PreparedModule,
        PresentModule,
    };
    use t3dd_settings::test_support::{
        common_value, file_origin, named_write, project_file, registry_of_sets,
    };
    use t3dd_settings::{
        EntryValue, FactSet, FileLayer, FileLimit, FilePosition, Lookup, ParsedSettingsFile,
        PublishTarget, SettingValue, SettingsBatch, SettingsBuilder, Source, VersionOut,
    };
    use t3dd_tasks::TaskSettings;
    use t3dd_topology::{CpuTopology, LevelDescription, TopologyDescription};

    use crate::settings::command::CommandSettings;

    /// A component of the module of the test.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "pieces.piece")]
    struct Piece {
        count: u32,
    }

    impl Component for Piece {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Piece>();
    }

    /// The set of components the module of the test declares.
    static PIECES: ComponentSet = ComponentSet {
        module: "pieces",
        components: &[Piece::DECL],
    };

    /// A module that declares one set of components; the test never prepares it.
    struct Pieces(&'static ComponentSet);

    impl ModuleDefinition for Pieces {
        fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
            let mut declared = ModuleDeclarations::new();
            declared.components(self.0);
            Ok(declared)
        }

        fn prepare(
            &self,
            _context: &mut PrepareContext<'_>,
        ) -> Result<Box<dyn PreparedModule>, EngineError> {
            Err(crate::boot::error::part(
                "the module of the test",
                &"it is only declared",
            ))
        }
    }

    /// The module of these tests that brings pieces, rightly described or not.
    const PIECES_MODULE: ModuleName = ModuleName("pieces");

    static P_PIECES: PresentModule = PresentModule::new(
        PIECES_MODULE,
        &[],
        HostSet::of(&[HostKind::Game]),
        &Pieces(&PIECES),
    );

    /// A component the module of the test declares outside its domain.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "elsewhere.piece")]
    struct Stray {
        count: u32,
    }

    impl Component for Stray {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Stray>();
    }

    /// The set of the module `pieces` that holds a component outside its domain.
    static STRAYS: ComponentSet = ComponentSet {
        module: "pieces",
        components: &[Stray::DECL],
    };

    static P_STRAYS: PresentModule = PresentModule::new(
        PIECES_MODULE,
        &[],
        HostSet::of(&[HostKind::Game]),
        &Pieces(&STRAYS),
    );

    /// The shape of the piece under another stable name, in the domain of the module.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "pieces.other")]
    struct Other {
        count: u32,
    }

    /// The piece declared with the description of another type.
    static PIECE_AS_OTHER: ComponentDecl = {
        let mut decl = ComponentDecl::of_cloneable::<Piece>();
        decl.desc = <Other as t3dd_reflect::Reflected>::TYPE_DESC;
        decl
    };

    /// The set of the module `pieces` that gives a component the description of another type.
    static MISDESCRIBED: ComponentSet = ComponentSet {
        module: "pieces",
        components: &[&PIECE_AS_OTHER],
    };

    static P_MISDESCRIBED: PresentModule = PresentModule::new(
        PIECES_MODULE,
        &[],
        HostSet::of(&[HostKind::Game]),
        &Pieces(&MISDESCRIBED),
    );

    /// Fixed (structure): the module of the test opens no thread.
    const NO_THREAD: usize = 0;

    /// A module that declares a set of components has it in the types of the main world.
    #[test]
    fn a_module_s_components_are_frozen_with_the_main_world() -> Result<(), EngineError> {
        let host = ModuleHost::declare(
            &[&P_PIECES],
            &[],
            host_values(NO_THREAD),
            MonotonicClock::start(),
        )?;
        let types = super::main_types(&super::world_declarations(Some(&host)), &host)?;
        assert!(
            types.key_of::<Piece>().is_some(),
            "the component of the module is frozen with the main world"
        );
        Ok(())
    }

    /// A component a module declares outside its domain is refused when the types freeze, the
    /// refusal naming the module and the type.
    #[test]
    fn a_module_component_outside_its_domain_is_refused() -> Result<(), EngineError> {
        let host = ModuleHost::declare(
            &[&P_STRAYS],
            &[],
            host_values(NO_THREAD),
            MonotonicClock::start(),
        )?;
        let Err(refused) = super::main_types(&super::world_declarations(Some(&host)), &host) else {
            panic!("a component outside the domain of its module is refused");
        };
        let text = crate::error_text(&refused);
        assert!(text.contains("module pieces"), "the module named: {text}");
        assert!(text.contains("elsewhere.piece"), "the type named: {text}");
        Ok(())
    }

    /// A component of the interface, declared predicted, which the freeze refuses.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "ui.hover")]
    struct Hover {
        since: u32,
    }

    static PREDICTED_HOVER: ComponentDecl =
        ComponentDecl::of_cloneable::<Hover>().predicted::<Hover>();

    /// The set of the module of the interface that holds a predicted component.
    static PREDICTED_UI: ComponentSet = ComponentSet {
        module: "ui",
        components: &[&PREDICTED_HOVER],
    };

    static P_PREDICTED_UI: PresentModule = PresentModule::new(
        ModuleName("ui"),
        &[],
        HostSet::of(&[HostKind::Game]),
        &Pieces(&PREDICTED_UI),
    );

    /// A component of the interface declared predicted is refused when the types freeze, the refusal
    /// naming the module present that declares it.
    #[test]
    fn a_predicted_component_of_the_interface_names_its_module() -> Result<(), EngineError> {
        let host = ModuleHost::declare(
            &[&P_PREDICTED_UI],
            &[],
            host_values(NO_THREAD),
            MonotonicClock::start(),
        )?;
        let Err(refused) = super::main_types(&super::world_declarations(Some(&host)), &host) else {
            panic!("a predicted component of the interface is refused");
        };
        let text = crate::error_text(&refused);
        assert!(text.contains("module ui"), "the module named: {text}");
        assert!(text.contains("ui.hover"), "the type named: {text}");
        Ok(())
    }

    /// A component a module gives the description of another type is refused when the types
    /// freeze, the refusal naming the module present that declares it.
    #[test]
    fn a_module_component_given_another_description_names_its_module() -> Result<(), EngineError> {
        let host = ModuleHost::declare(
            &[&P_MISDESCRIBED],
            &[],
            host_values(NO_THREAD),
            MonotonicClock::start(),
        )?;
        let Err(refused) = super::main_types(&super::world_declarations(Some(&host)), &host) else {
            panic!("a component given the description of another type is refused");
        };
        let text = crate::error_text(&refused);
        assert!(text.contains("module pieces"), "the module named: {text}");
        assert!(
            text.contains("pieces.other"),
            "the description named: {text}"
        );
        Ok(())
    }

    /// The rules of the main world say a size of a chunk given when the project writes it, even
    /// the one the rule gives, and left to the rule otherwise: the size is the same.
    #[test]
    fn the_main_world_tells_a_chunk_size_written_from_the_one_of_the_rule() -> Outcome {
        let topology = CpuTopology::from_description(&TopologyDescription::of_levels(
            vec![LevelDescription::cores("p", 4)],
            64,
            16_384,
        ))?;
        let rules = |values: &[(&str, SettingValue)]| -> Outcome<EcsRules> {
            let registry = registry_of_sets(
                HostKind::Tool,
                &[("ecs", EcsChunkSettings::DECL)],
                FactSet::new(),
                Some(values),
            )?;
            let facts = super::WorldFacts {
                topology: &topology,
                memory_budget_bytes: 1 << 30,
                rate: super::main_rate(&registry),
            };
            Ok(super::main_rules(&registry, &facts))
        };
        let by_rule = rules(&[])?;
        assert_eq!(by_rule.chunk_target_bytes, None);
        let size = by_rule.chunk_target();
        let written = rules(&[(
            EcsChunkSettings::TARGET_BYTES_NAME,
            SettingValue::Unsigned(u64::from(size)),
        )])?;
        assert_eq!(written.chunk_target_bytes, Some(size));
        Ok(())
    }

    /// The share of the queue the calls waiting for a long undo take, changed in a session,
    /// reaches the budget of the boundary once the world applied the version. Fault caught: the
    /// setting left out of the reading, its default kept for ever.
    #[test]
    fn the_wait_for_a_long_undo_changed_in_a_world_reaches_its_boundary() -> Outcome {
        let mut registry = registry_of_sets(
            HostKind::Tool,
            &[("command", CommandSettings::DECL)],
            FactSet::new(),
            None,
        )?;
        let track = TrackId::MAIN;
        let mut world = World::new(&TypeRegistry::new().freeze()?, &test_rules())?;
        world.install_settings(
            registry.track_born(track, None, None),
            registry.decl_index(),
        )?;
        let rate = super::main_rate(&registry);
        let read = |world: &World| super::boundary_in_world(world, rate).0.undo_wait_permille;
        let declared = CommandSettings::default().undo_wait_permille;
        assert_eq!(read(&world), declared);
        let given = *CommandSettings::UNDO_WAIT_PERMILLE_RANGE.start();
        assert_ne!(given, declared);
        let mut batch = SettingsBatch::new();
        batch.push(
            1,
            named_write(
                Source::Session,
                CommandSettings::UNDO_WAIT_PERMILLE_NAME,
                EntryValue::Value(SettingValue::Unsigned(u64::from(given))),
            ),
        );
        let mut out = VersionOut::new();
        let mut version = registry
            .apply_batch(&mut batch, &mut out)
            .ok_or_else(|| format!("a version: {:?}", out.replies))?;
        let mut delta = version
            .take_delta(PublishTarget::Track(track))
            .ok_or("a delta")?;
        world.apply_settings_delta(&mut delta)?;
        assert_eq!(read(&world), given);
        Ok(())
    }

    /// A setting of the scheduler left to its rule by `auto` is not an author's value; a number
    /// written is, even the one the rule gives.
    #[test]
    fn a_setting_left_to_the_rule_by_auto_is_not_authored() -> Outcome {
        let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
        t3dd_tasks::declare_sets(&mut builder)?;
        let (mut registry, _) = builder.freeze()?;
        let name = TaskSettings::SERVICE_WORKERS_NAME;
        let ruled = common_value(&registry, name).ok_or("the count of the rule")?;
        let mut write = |value: EntryValue| {
            let mut batch = SettingsBatch::new();
            batch.push(1, named_write(Source::Session, name, value));
            registry.apply_batch(&mut batch, &mut VersionOut::new());
            crate::settings::authored(&registry, name)
        };
        assert!(write(EntryValue::Value(ruled)));
        assert!(!write(EntryValue::Auto));
        Ok(())
    }

    /// A value written that runs, given back to the rule, still runs until the host starts again:
    /// the scheduler keeps it until then, never its own rule.
    #[test]
    fn a_setting_given_back_to_the_rule_stays_authored_until_the_reload() -> Outcome {
        let name = TaskSettings::MAX_PARTICIPANTS_NAME;
        let most = *TaskSettings::MAX_PARTICIPANTS_RANGE.end();
        let written = SettingValue::Unsigned(u64::from(most));
        let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
        t3dd_tasks::declare_sets(&mut builder)?;
        let file = project_file(builder.decl_index(), &[(name, written.clone())]);
        builder.add_source_file(file);
        let (mut registry, _) = builder.freeze()?;
        assert!(crate::settings::authored(&registry, name));
        let mut batch = SettingsBatch::new();
        batch.push(1, named_write(Source::Session, name, EntryValue::Auto));
        registry.apply_batch(&mut batch, &mut VersionOut::new());
        assert_ne!(common_value(&registry, name), Some(written));
        assert!(crate::settings::authored(&registry, name));
        Ok(())
    }

    /// A limit of the device under the value of the rule holds in the scheduler too: it takes
    /// the value brought within it, never its own rule, which does not know the limit.
    #[test]
    fn a_rule_a_limit_of_the_device_bounds_is_taken_bounded() -> Outcome {
        let named = || -> Result<SettingsBuilder, t3dd_settings::SettingsError> {
            let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
            t3dd_tasks::declare_sets(&mut builder)?;
            Ok(builder)
        };
        let (free, _) = named()?.freeze()?;
        let name = TaskSettings::GLOBAL_QUEUE_SLOTS_NAME;
        assert!(!crate::settings::authored(&free, name));
        let ruled = common_value(&free, name)
            .and_then(|value| value.as_unsigned())
            .ok_or("the count of the rule")?;
        let Lookup::Found { key, .. } = free.decl_index().lookup(name) else {
            return Err("the setting is declared".into());
        };
        let device = NameKey::new("handheld")?;
        let mut project =
            ParsedSettingsFile::new(file_origin(FileLayer::Project, t3dd_settings::PROJECT_FILE));
        project.platform_order = Some(vec![device]);
        let mut platform = ParsedSettingsFile::new(file_origin(
            FileLayer::Platform(device),
            "settings/platforms/handheld.toml",
        ));
        let least = SettingValue::Unsigned(ruled / 2);
        platform.limits = vec![FileLimit {
            key,
            min: None,
            max: Some(least.clone()),
            at: FilePosition::default(),
        }];
        let mut bounded = named()?;
        bounded.add_source_file(project);
        bounded.add_source_file(platform);
        let (bounded, _) = bounded.freeze()?;
        assert_eq!(common_value(&bounded, name), Some(least));
        assert!(crate::settings::authored(&bounded, name));
        Ok(())
    }
}
