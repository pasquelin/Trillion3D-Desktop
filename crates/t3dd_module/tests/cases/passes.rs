//! The counts of passes of the recipes of node S3, in a host that holds `ecs.spatial.*`
//! (`docs/design/ecs.md` amendment 46 point 2, amendment 53 point 3): the propagation, which
//! every world brings, keeps its count from one recipe to the next.

use std::sync::Arc;

use t3dd_base::TrackId;
use t3dd_ecs::settings::EcsSpatialSettings;
use t3dd_ecs::spatial::PROPAGATE;
use t3dd_ecs::{AuthorityCheck, World};
use t3dd_frame::conductor::{LotChoice, TrackHook};
use t3dd_frame::service::ServiceTemplate;
use t3dd_frame::step::{OwnedStepSettings, OwnedStepTarget, StepTemplate};
use t3dd_frame::track::FrameError;
use t3dd_module::{GraphRecipe, ModuleHost, ModuleStateSettings, ServiceContext};
use t3dd_settings::FactSet;
use t3dd_settings::commands::SettingsService;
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

/// The settings service of a host that holds `ecs.spatial.*`.
fn spatial_service() -> Outcome<SettingsService> {
    settings_service(
        &[
            ("ecs", EcsSpatialSettings::DECL),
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
