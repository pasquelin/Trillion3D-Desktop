//! The upkeep of the storage of a world (docs/design/ecs.md §3.9): a share taken for the upkeep
//! alone holds the storage but binds no graph, so the mode of authority stays free to change;
//! the world takes no new keys while one lives; each share, at its end, gives back the count
//! it was taken from. The nodes of the step `trim` plan nothing while no trim is asked.

#[path = "common/machine.rs"]
mod machine;

use t3dd_ecs::stage::RekeyRefusal;
use t3dd_ecs::{
    AuthorityCheck, Component, ComponentDecl, ComponentSet, EcsError, EntityHandle, FrozenTypes,
    ReflectedValues, TypeRegistry, World, component_set, trim_nodes,
};
use t3dd_reflect::Reflect;
use t3dd_tasks::{FrameTask, NodeKind, PlanInput};

/// The result of a test that may fail on an error of the world.
type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A heap of sand: a value with a column.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "upkeep.sand")]
struct Sand(u32);

static UPKEEP: ComponentSet = component_set!(upkeep: Sand);

/// The types of the trial, frozen anew at each call: a freeze of its own each time.
fn types() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&UPKEEP);
    registry.freeze()
}

/// A world of the types of the trial, of chunks of a page of the machine, from one row.
fn world() -> Result<World, EcsError> {
    let rules = machine::rules_with_chunk(machine::rules().facts.page_bytes, 1);
    World::new(&types()?, &rules)
}

/// The rows made, then destroyed, in a world: their chunks, emptied, pass the reserve of the
/// column by many.
const EMPTIED_ROWS: u32 = 10_000;

/// A world of the types of the trial whose `EMPTIED_ROWS` rows were made, then destroyed.
fn emptied_world() -> Result<World, EcsError> {
    let mut world = world()?;
    let made = (0..EMPTIED_ROWS)
        .map(|at| {
            let sand = Sand(at);
            let values: [(&ComponentDecl, &dyn Reflect); 1] = [(Sand::DECL, &sand)];
            world.create_now(&mut ReflectedValues(&values))
        })
        .collect::<Result<Vec<EntityHandle>, EcsError>>()?;
    for entity in made {
        world.destroy_now(entity)?;
    }
    Ok(world)
}

/// The tasks of the nodes of the step `trim` of `world`, bound to it.
fn bound_trim_tasks(world: &World) -> Result<Vec<Box<dyn FrameTask>>, Box<dyn std::error::Error>> {
    let mut binding = world.storage_binding()?;
    let mut tasks = Vec::new();
    for node in trim_nodes(world.id(), world.types()).take_nodes() {
        let NodeKind::Parallel(mut task) = node.kind else {
            return Err("a node of the step `trim` is parallel".into());
        };
        task.bind(&mut binding)
            .map_err(|refused| format!("refused: {:?}", refused.code))?;
        tasks.push(task);
    }
    Ok(tasks)
}

/// The blocks the plans of `tasks` give, summed.
fn planned(tasks: &[Box<dyn FrameTask>]) -> u32 {
    let input = PlanInput {
        participants: 1,
        version: 0,
    };
    tasks.iter().map(|task| task.plan(&input).blocks).sum()
}

/// The other mode of authority than `mode`.
fn other(mode: AuthorityCheck) -> AuthorityCheck {
    match mode {
        AuthorityCheck::Off => AuthorityCheck::Remote,
        AuthorityCheck::Remote => AuthorityCheck::Off,
    }
}

#[test]
fn an_upkeep_share_leaves_the_authority_free() -> Outcome {
    let mut world = world()?;
    let mut binding = world.storage_binding()?;
    let upkeep = binding.upkeep_share();
    drop(binding);
    // A share of upkeep alive: the mode changes at once, nothing waits.
    let mode = other(world.authority_check());
    world.set_authority_check(mode)?;
    assert_eq!(world.authority_check(), mode);
    assert_eq!(world.authority_check_waiting(), None);
    // A share of a graph beside it: the world is bound, the mode refused.
    let mut binding = world.storage_binding()?;
    let graph = binding.share();
    drop(binding);
    assert_eq!(
        world.set_authority_check(other(mode)).err(),
        Some(EcsError::AuthorityWhileBound)
    );
    drop(graph);
    world.set_authority_check(other(mode))?;
    drop(upkeep);
    Ok(())
}

#[test]
fn rekey_refused_while_an_upkeep_share_lives() -> Outcome {
    let mut world = world()?;
    let next = types()?;
    let mut binding = world.storage_binding()?;
    let upkeep = binding.upkeep_share();
    drop(binding);
    assert_eq!(
        world.rekey(&next).err(),
        Some(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::SharesAlive { shares: 1 },
        })
    );
    // The share let go: taken.
    drop(upkeep);
    world.rekey(&next)?;
    assert_eq!(world.types().stamp(), next.stamp());
    Ok(())
}

#[test]
fn each_share_ends_in_its_own_count() -> Outcome {
    let mut world = world()?;
    let mut binding = world.storage_binding()?;
    let (graph, upkeep) = (binding.share(), binding.upkeep_share());
    drop(binding);
    // `world.status` shows every share alive, of a graph or of upkeep.
    assert_eq!(world.status()?.storage_shares, 2);
    // The share of upkeep ends: the count of the graph keeps its share, the world stays bound.
    drop(upkeep);
    assert_eq!(world.status()?.storage_shares, 1);
    let mode = other(world.authority_check());
    assert_eq!(
        world.set_authority_check(mode).err(),
        Some(EcsError::AuthorityWhileBound)
    );
    // A share of upkeep again, then the share of the graph ends: the count of upkeep keeps
    // its share, and the world is bound no more.
    let mut binding = world.storage_binding()?;
    let upkeep = binding.upkeep_share();
    drop(binding);
    drop(graph);
    assert_eq!(world.status()?.storage_shares, 1);
    world.set_authority_check(mode)?;
    drop(upkeep);
    assert_eq!(world.status()?.storage_shares, 0);
    Ok(())
}

#[test]
fn a_trim_node_plans_nothing_without_the_request() -> Outcome {
    let mut world = emptied_world()?;
    let tasks = bound_trim_tasks(&world)?;
    assert!(!tasks.is_empty());
    // Chunks to give back, no trim asked: nothing planned.
    assert_eq!(planned(&tasks), 0);
    // Asked: planned, as long as the request is up.
    world.set_trim_requested(true);
    assert!(planned(&tasks) > 0);
    world.set_trim_requested(false);
    assert_eq!(planned(&tasks), 0);
    Ok(())
}

#[test]
fn bound_trim_nodes_leave_the_authority_free() -> Outcome {
    let mut world = world()?;
    let tasks = bound_trim_tasks(&world)?;
    assert!(!tasks.is_empty());
    // Each node holds a share of upkeep: shown, the storage held, no graph bound.
    assert_eq!(world.status()?.storage_shares, u32::try_from(tasks.len())?);
    let mode = other(world.authority_check());
    world.set_authority_check(mode)?;
    assert_eq!(world.authority_check(), mode);
    drop(tasks);
    assert_eq!(world.status()?.storage_shares, 0);
    Ok(())
}
