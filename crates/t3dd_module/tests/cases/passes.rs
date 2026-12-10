//! The counts of passes of the recipes of node S3, in a host that holds `ecs.spatial.*`
//! (`docs/design/ecs.md` amendment 46 point 2, amendment 53 point 3): the propagation, which
//! every world brings, keeps its count from one recipe to the next; and a new value of a setting
//! that waits for a new graph of steps, written on a running host, compiles the graph again and
//! is said reloaded once its graphs are in force (amendment 54).

use std::sync::Arc;

use t3dd_base::{Nanos, TrackId};
use t3dd_ecs::settings::{EcsAuthoritySettings, EcsSpatialSettings};
use t3dd_ecs::spatial::PROPAGATE;
use t3dd_ecs::{AuthorityCheck, World};
use t3dd_frame::conductor::{LotChoice, TrackHook};
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget, StepTemplate};
use t3dd_frame::track::FrameError;
use t3dd_module::{
    GraphRecipe, ModuleHost, ModuleStateSettings, ServeLent, ServeReport, ServiceContext,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::test_support::{project_file, session_write, setting_key};
use t3dd_settings::{
    Address, FactSet, ReplyOutcome, SettingRef, SettingType, SettingValue, SettingsEntry,
    SourceSnapshot, TrackName, prepare_source,
};
use t3dd_tasks::{GraphSpec, Scheduler};

use super::common::{
    Outcome, TRACK, closed, commands, prepared_host, scheduler, serve_with, settings_service, world,
};

/// Counts the nodes of the propagation in each graph of steps it judges.
#[derive(Default)]
struct PropagationNodes(Option<usize>);

impl TrackHook for PropagationNodes {
    /// Never asked: the hook only judges the graphs the recipes compile.
    fn next_lot(&mut self, track: TrackId) -> LotChoice {
        LotChoice::NotYet { wake_on: track }
    }

    fn validate_graph(&mut self, _track: TrackId, graph: &GraphSpec) -> Result<(), FrameError> {
        let nodes = graph
            .nodes
            .iter()
            .filter(|node| node.name == PROPAGATE.name);
        self.0 = Some(nodes.count());
        Ok(())
    }
}

/// The settings service of a host that holds `ecs.spatial.*` and `ecs.authority.*`.
fn spatial_service() -> Outcome<SettingsService> {
    settings_service(
        &[
            ("ecs", EcsSpatialSettings::DECL),
            ("ecs", EcsAuthoritySettings::DECL),
            ("module", ModuleStateSettings::DECL),
        ],
        &[("modules", &[])],
        FactSet::new(),
        &[],
    )
}

/// The target of the launch for `world`, its counts of passes read in the registry of
/// `service` as the facade reads them.
fn launch_target(world: &World, service: &SettingsService) -> OwnedStepTarget {
    let registry = service.registry();
    let mut settings = OwnedStepSettings {
        index: Arc::new(registry.decl_index().clone()),
        counts: Vec::new(),
    };
    settings.read_counts(&mut core::iter::empty(), &|key| registry.common_count(key));
    OwnedStepTarget {
        world: world.id(),
        types: Arc::new(world.types().clone()),
        authority: AuthorityCheck::Off,
        settings,
    }
}

/// The nodes of the propagation in the graph of steps `recipe` compiles.
fn propagation_nodes(
    recipe: &GraphRecipe,
    scheduler: &Scheduler,
    commands: &Arc<t3dd_command::Registry>,
) -> Result<usize, FrameError> {
    let mut hook = PropagationNodes::default();
    recipe.compile(
        &scheduler.graph_compiler(),
        StepTemplate::ordinary(),
        ServiceTemplate::main(Arc::clone(commands)),
        Some((TRACK, &mut hook)),
    )?;
    Ok(hook.0.unwrap_or(0))
}

/// A host launched in a registry that holds `ecs.spatial.*`, its launch compiled and in force:
/// the host, its world, the service, and the nodes of the propagation of the launch.
fn launched_in_force(
    scheduler: &Scheduler,
    commands: &Arc<t3dd_command::Registry>,
    service: &mut SettingsService,
) -> Outcome<(ModuleHost, World, usize)> {
    let mut world = world()?;
    world.install_settings(service.registry_mut().track_born(TRACK, None, None))?;
    let mut host = prepared_host(&[], true, scheduler, commands)?;
    let target = launch_target(&world, service);
    let launch = host.launch_recipe(target, service.registry().set_count())?;
    let nodes = propagation_nodes(&launch, scheduler, commands)?;
    host.graphs_in_force(launch.generation());
    host.board().give_recipe_back(launch);
    Ok((host, world, nodes))
}

/// A second recipe of a host that holds `ecs.spatial.*` keeps the count of the propagation:
/// its graph of steps compiles, the propagation in the declared passes, never refused for a
/// count not read (`ecs.passes_refused`).
#[test]
fn a_second_recipe_keeps_the_passes_of_the_propagation() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = spatial_service()?;
    let (mut host, mut world, launched) = launched_in_force(&scheduler, &commands, &mut service)?;
    let declared = usize::try_from(EcsSpatialSettings::default().depth_passes)?;
    assert_eq!(launched, declared);
    let types = Arc::new(world.types().clone());
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    // The types of the main world changed: a second recipe is due.
    host.types_changed(types);
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert!(report.recipe_built, "{report:?}");
    let second = host
        .board()
        .take_recipe()
        .ok_or("the second recipe is posted")?;
    assert_eq!(propagation_nodes(&second, &scheduler, &commands)?, declared);
    host.board().give_recipe_back(second);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A lot of service of the settings up to node S3, at the instant `at`: node S1 applies what
/// waited, node S2 applies `write` when given, the pass closes. The count of the values each
/// `Reloaded` node S1 applied made running, in their order.
fn settings_lot(
    service: &mut SettingsService,
    commands: &t3dd_command::Registry,
    at: u64,
    write: Option<SettingsEntry>,
) -> Vec<u32> {
    service.begin_lot(Nanos(at), commands);
    // Node S1 opens a pass, which its answers are the answers of, only when entries wait.
    let waited = service.next_due() == Some(Nanos(at));
    service.apply_waiting();
    let reloaded = service
        .replies()
        .iter()
        .filter(|_| waited)
        .filter_map(|reply| match reply.outcome {
            ReplyOutcome::Reloaded { applied } => Some(applied),
            _ => None,
        })
        .collect();
    if let Some(write) = write {
        let written = service.apply(0, write);
        assert!(
            matches!(
                written,
                ReplyOutcome::Written(Ok(_)) | ReplyOutcome::Swapped(_)
            ),
            "{written:?}"
        );
    }
    service.close_pass(commands);
    reloaded
}

/// Node S3 lent `service`, as the facade lends it, without a budget and with nothing said in
/// force: the graphs come in force only when a test says so.
fn node_s3(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    service: &mut SettingsService,
) -> ServeReport {
    host.serve(
        ctx,
        ServeLent {
            settings: Some(service),
            budget: None,
        },
    )
}

/// The value of `setting` that runs in the world of the tests, and the one that would.
fn running_and_effective(
    service: &SettingsService,
    setting: SettingRef,
) -> Outcome<(Option<SettingValue>, Option<SettingValue>)> {
    let registry = service.registry();
    let name = setting.decl().ok_or("the setting is declared")?.name;
    let key = setting_key(registry.decl_index(), name);
    let address = Address::Track(TrackName::Id(TRACK));
    Ok((
        registry.running(key, address).cloned(),
        registry.effective(key, address).cloned(),
    ))
}

/// After the graphs that hold a new value come in force: the next pass of node S3 says the graph
/// reloaded, node S1 of the next lot makes the value running, once; no recipe follows, and the
/// lot after says nothing more. `first` is the instant of the first of those lots; gives the
/// counts each `Reloaded` made running.
fn reloaded_once(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    (service, commands): (&mut SettingsService, &t3dd_command::Registry),
    first: u64,
) -> Vec<u32> {
    let mut said = Vec::new();
    for at in first..first + 3 {
        said.extend(settings_lot(service, commands, at, None));
        let report = node_s3(host, ctx, service);
        assert!(!report.recipe_built, "lot {at}: {report:?}");
    }
    assert_eq!(service.next_due(), None, "nothing more is owed");
    said
}

/// `ecs.spatial.depth_passes` written on a running host, by the project file read again: the
/// next recipe of node S3 compiles the propagation in the new count of passes, its graphs come
/// in force at the generation in force, and only once they are in force is the value said
/// running, by one `Reloaded`. Before amendment 54, the value waited for ever and no graph was
/// compiled again.
#[test]
fn a_count_of_passes_written_on_a_running_host_compiles_the_graph_again() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = spatial_service()?;
    let (mut host, mut world, launched) = launched_in_force(&scheduler, &commands, &mut service)?;
    let declared = EcsSpatialSettings::default().depth_passes;
    assert_eq!(launched, usize::try_from(declared)?);
    // Within the bounds of the setting, and another count.
    let written = declared / 2;
    let setting = EcsSpatialSettings::DEPTH_PASSES;
    let name = setting.decl().ok_or("the setting is declared")?.name;
    let file = project_file(
        service.registry().decl_index(),
        &[(name, SettingValue::Unsigned(u64::from(written)))],
    );
    let swap =
        SettingsEntry::SwapSource(Box::new(prepare_source(&SourceSnapshot::default(), file)));
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    assert!(settings_lot(&mut service, &commands, 1, Some(swap)).is_empty());
    let report = node_s3(&mut host, &mut ctx, &mut service);
    assert!(report.recipe_built, "{report:?}");
    let recipe = host.board().take_recipe().ok_or("the recipe is posted")?;
    assert!(
        recipe.renews_graphs_in_force(),
        "not out of date at its generation"
    );
    assert_eq!(
        propagation_nodes(&recipe, &scheduler, &commands)?,
        usize::try_from(written)?
    );
    // Compiled, not in force yet: the value still waits, a lot after as well.
    let waiting = (
        Some(SettingValue::Unsigned(u64::from(declared))),
        Some(SettingValue::Unsigned(u64::from(written))),
    );
    assert_eq!(running_and_effective(&service, setting)?, waiting);
    assert!(settings_lot(&mut service, &commands, 2, None).is_empty());
    assert!(!node_s3(&mut host, &mut ctx, &mut service).recipe_built);
    assert_eq!(running_and_effective(&service, setting)?, waiting);
    // Its graphs installed.
    host.graphs_in_force(recipe.generation());
    host.board().give_recipe_back(recipe);
    assert_eq!(
        reloaded_once(&mut host, &mut ctx, (&mut service, &commands), 3),
        [1]
    );
    let (running, effective) = running_and_effective(&service, setting)?;
    assert_eq!(running, effective);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// `ecs.authority.check` of the main world written on a running host: the next recipe of node S3
/// is built for the new mode, its graphs carry it, and the value is said running, by one
/// `Reloaded`, once they are in force. Before amendment 54, the value waited for ever and no
/// graph was compiled again.
#[test]
fn a_mode_of_authority_written_on_a_running_host_compiles_the_graph_again() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = spatial_service()?;
    let (mut host, mut world, _) = launched_in_force(&scheduler, &commands, &mut service)?;
    let setting = EcsAuthoritySettings::CHECK;
    let declared = EcsAuthoritySettings::default().check;
    let written = AuthorityCheck::Remote;
    assert_ne!(written, declared);
    let write = session_write(
        setting,
        Address::Track(TrackName::Id(TRACK)),
        written.to_value(),
    );
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    assert!(settings_lot(&mut service, &commands, 1, Some(write)).is_empty());
    let report = node_s3(&mut host, &mut ctx, &mut service);
    assert!(report.recipe_built, "{report:?}");
    let recipe = host.board().take_recipe().ok_or("the recipe is posted")?;
    assert_eq!(recipe.authority(), Some(written));
    // The graphs, which hold the board by their node of service, go at once.
    let carried = recipe
        .compile(
            &scheduler.graph_compiler(),
            StepTemplate::ordinary(),
            ServiceTemplate::main(Arc::clone(&commands)),
            None,
        )?
        .authority;
    assert_eq!(carried, Some(written), "the graphs carry the new mode");
    assert_eq!(
        running_and_effective(&service, setting)?,
        (Some(declared.to_value()), Some(written.to_value()))
    );
    host.graphs_in_force(recipe.generation());
    host.board().give_recipe_back(recipe);
    assert_eq!(
        reloaded_once(&mut host, &mut ctx, (&mut service, &commands), 2),
        [1]
    );
    assert_eq!(
        running_and_effective(&service, setting)?,
        (Some(written.to_value()), Some(written.to_value()))
    );
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
