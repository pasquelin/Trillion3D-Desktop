//! The world prepared for the systems of a graph, then bound (docs/design/ecs.md §3.9,
//! amendment 24 point 3): one share per node that reaches the storage, given back with the
//! graph; a graph refused for a wrong value or another world; the graphs of a track that is
//! born bound to the world reserved for it; the tables of the step's write summary kept per
//! graph; no preparation while a binding lives; the readers of events of the inboxes kept by
//! graph and rank, none left behind by a graph compiled again (amendment 24 point 11).

use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{
    ApplyPoint, EcsError, GraphSlot, GraphSystems, SystemSetup, World, WorldId, apply_nodes,
};
use t3dd_tasks::NodeRank;

use crate::runner::{Machine, Runner, compile};
use crate::support::{
    ADVANCE, FLOCK, FLOCK_RESOURCES, LISTEN, Outcome, Position, SPAWN, STEER, Speed, WRAP, Wrapped,
    flock, rules,
};

/// The shares of the storage held by nodes of `world`.
fn shares(world: &World) -> Result<u32, EcsError> {
    Ok(world.status()?.storage_shares)
}

/// The count of nodes of store of the point of application of `world`.
fn store_nodes(world: &World) -> usize {
    apply_nodes(world.id(), world.types(), ApplyPoint::AfterSimulate)
        .stores
        .len()
}

#[test]
fn one_share_per_bound_node() -> Outcome {
    let runner = Runner::start(0)?;
    let mut world = flock(8)?;
    let types = world.types().clone();
    let compiled = compile(world.id(), &types, &[&ADVANCE, &WRAP])?;
    world.prepare_systems(GraphSlot(0), &compiled.systems)?;
    let graph = runner.scheduler.compile_graph(compiled.spec)?;
    let mut binding = world.storage_binding()?;
    let bound = graph
        .bind(&mut binding)
        .map_err(|refused| refused.node.to_owned())?;
    drop(binding);
    // Two systems and the nodes of store take one share each; the exclusive nodes (open,
    // plan, entities and log, close) none.
    assert_eq!(usize::try_from(shares(&world)?)?, 2 + store_nodes(&world));
    drop(bound);
    Ok(())
}

#[test]
fn storage_shares_released_with_graph() -> Outcome {
    let mut runner = Runner::start(0)?;
    let mut world = flock(8)?;
    let types = world.types().clone();
    let compiled = compile(world.id(), &types, &[&ADVANCE, &WRAP])?;
    world.prepare_systems(GraphSlot(0), &compiled.systems)?;
    let graph = runner.scheduler.compile_graph(compiled.spec)?;
    let mut binding = world.storage_binding()?;
    let bound = graph
        .bind(&mut binding)
        .map_err(|refused| refused.node.to_owned())?;
    drop(binding);
    assert!(shares(&world)? > 0);
    // Installed, then the slot given back: every share with it, once the task of service
    // frees the body given back.
    let slot = runner.scheduler.reserve_graph_slot()?;
    runner
        .scheduler
        .install_graph(slot, bound)
        .map_err(|refused| refused.error)?;
    assert!(shares(&world)? > 0);
    runner.scheduler.release_graph_slot(slot)?;
    runner.settle(|| Ok(shares(&world)? == 0))?;
    assert_eq!(shares(&world)?, 0);
    Ok(())
}

#[test]
fn bind_wrong_value_refuses_graph() -> Outcome {
    let runner = Runner::start(0)?;
    let mut world = flock(4)?;
    let types = world.types().clone();
    let compiled = compile(world.id(), &types, &[&ADVANCE])?;
    world.prepare_systems(GraphSlot(0), &compiled.systems)?;
    let graph = runner.scheduler.compile_graph(compiled.spec)?;
    let mut not_a_binding = 7_u32;
    let refused = graph
        .bind(&mut not_a_binding)
        .err()
        .ok_or("the graph was bound to a number")?;
    assert_eq!(refused.error.code, t3dd_ecs::codes::BIND_WRONG_VALUE);
    // The node of the system refuses, before the nodes of the point of application.
    assert_eq!(refused.node, "flock.advance");
    // No node keeps a share, once the graph refused is given back.
    drop(refused);
    assert_eq!(shares(&world)?, 0);
    Ok(())
}

#[test]
fn graph_for_other_world_refused() -> Outcome {
    let runner = Runner::start(0)?;
    let mut first = flock(4)?;
    let types = first.types().clone();
    // A second world of the very same types: only its identity differs.
    let mut second = World::new(&types, &rules())?;
    let compiled = compile(first.id(), &types, &[&ADVANCE, &WRAP])?;
    // The systems of the first world refused by the second.
    assert_eq!(
        second
            .prepare_systems(GraphSlot(0), &compiled.systems)
            .err(),
        Some(EcsError::BindWrongValue)
    );
    first.prepare_systems(GraphSlot(0), &compiled.systems)?;
    let graph = runner.scheduler.compile_graph(compiled.spec)?;
    let mut binding = second.storage_binding()?;
    let refused = graph
        .bind(&mut binding)
        .err()
        .ok_or("bound to another world")?;
    drop(binding);
    assert_eq!(refused.error.code, t3dd_ecs::codes::BIND_WRONG_VALUE);
    // The first node of a system refuses: it names its world, not only its writer.
    assert_eq!(refused.node, "flock.advance");
    drop(refused);
    assert_eq!(shares(&second)?, 0);
    assert_eq!(shares(&first)?, 0);
    Ok(())
}

#[test]
fn newborn_track_graphs_bind_to_reserved_world() -> Outcome {
    let runner = Runner::start(0)?;
    let mut registry = t3dd_ecs::TypeRegistry::new();
    registry.declare(&FLOCK);
    registry.declare_resources(&FLOCK_RESOURCES);
    let types = registry.freeze()?;
    // The identity reserved first, the graph compiled for it before the world exists.
    let reserved = WorldId::reserve();
    let compiled = compile(reserved.id(), &types, &[&ADVANCE, &WRAP])?;
    let graph = runner.scheduler.compile_graph(compiled.spec)?;
    let mut world = World::with_reserved_id(reserved, &types, &rules())?;
    world.prepare_systems(GraphSlot(0), &compiled.systems)?;
    let mut binding = world.storage_binding()?;
    let bound = graph
        .bind(&mut binding)
        .map_err(|refused| refused.node.to_owned())?;
    drop(binding);
    assert_eq!(usize::try_from(shares(&world)?)?, 2 + store_nodes(&world));
    drop(bound);
    assert_eq!(shares(&world)?, 0);
    Ok(())
}

#[test]
fn prepare_refused_while_binding_open() -> Outcome {
    let mut world = flock(2)?;
    let types = world.types().clone();
    let compiled = compile(world.id(), &types, &[&ADVANCE])?;
    let binding = world.storage_binding()?;
    assert_eq!(
        world.prepare_systems(GraphSlot(0), &compiled.systems).err(),
        Some(EcsError::BindingOpen)
    );
    drop(binding);
    world.prepare_systems(GraphSlot(0), &compiled.systems)?;
    // In a step too.
    let start = world.version().0 + 1;
    let step = VersionRange {
        start: WorldVersion(start),
        end: WorldVersion(start + 1),
    };
    world.open_step(step)?;
    assert_eq!(
        world.prepare_systems(GraphSlot(0), &compiled.systems).err(),
        Some(EcsError::StepOpen)
    );
    world.abandon_step();
    Ok(())
}

/// A step of three nodes in which the node of rank 1 writes every place (`Position`) or every
/// speed (`Speed`); whether the step's write summary of `graph` says the step wrote.
fn step_writing(world: &mut World, speed: bool, graph: GraphSlot) -> Result<bool, EcsError> {
    let start = world.version().0 + 1;
    let step = VersionRange {
        start: WorldVersion(start),
        end: WorldVersion(start + 3),
    };
    world.open_step(step)?;
    world.enter_node(WorldVersion(start + 1))?;
    if speed {
        let mut speeds = QueryState::<&mut Speed>::new(world.types())?;
        world
            .query(&mut speeds, WorldVersion(0))?
            .for_each(|mut speed| speed.x += 1.0)?;
    } else {
        let mut places = QueryState::<&mut Position>::new(world.types())?;
        world
            .query(&mut places, WorldVersion(0))?
            .for_each(|mut place| place.x += 1.0)?;
    }
    let mut ran = NodeSet::for_graph(graph, 3);
    ran.insert(NodeRank(1));
    Ok(world.written_in(step, &ran))
}

#[test]
fn prepared_systems_match_graph() -> Outcome {
    let mut world = flock(4)?;
    let types = world.types().clone();
    // `advance` at rank 1 writes the places.
    let compiled = compile(world.id(), &types, &[&ADVANCE, &WRAP])?;
    world.prepare_systems(GraphSlot(0), &compiled.systems)?;
    assert!(step_writing(&mut world, false, GraphSlot(0))?);
    assert!(!step_writing(&mut world, true, GraphSlot(0))?);
    // A second preparation replaces: rank 1 now writes the speeds.
    let speed = types.key_of::<Speed>().ok_or(EcsError::UnknownType)?;
    let mut replaced = GraphSystems::new(world.id(), &types);
    replaced.add_node_writes(NodeRank(1), &[speed], &[])?;
    world.prepare_systems(GraphSlot(0), &replaced)?;
    assert!(!step_writing(&mut world, false, GraphSlot(0))?);
    assert!(step_writing(&mut world, true, GraphSlot(0))?);
    // The writer of `wrap` (rank 2) is no longer named: retired, a node built for it is
    // refused at its binding; prepared again, it binds.
    let runner = Runner::start(0)?;
    let wrap = WRAP.build_for(&SystemSetup::new(world.id(), &types, NodeRank(2)))?;
    let mut spec = t3dd_tasks::GraphSpec { nodes: Vec::new() };
    spec.nodes.push(wrap.into_node_spec());
    let graph = runner.scheduler.compile_graph(spec)?;
    let mut binding = world.storage_binding()?;
    let refused = graph
        .bind(&mut binding)
        .err()
        .ok_or("bound without writer")?;
    drop(binding);
    assert_eq!(refused.error.code, t3dd_ecs::codes::BIND_WRONG_VALUE);
    drop(refused);
    let mut systems = GraphSystems::new(world.id(), &types);
    let wrap = WRAP.build_for(&SystemSetup::new(world.id(), &types, NodeRank(2)))?;
    systems.add(NodeRank(2), &WRAP, &wrap)?;
    world.prepare_systems(GraphSlot(0), &systems)?;
    let mut spec = t3dd_tasks::GraphSpec { nodes: Vec::new() };
    spec.nodes.push(wrap.into_node_spec());
    let graph = runner.scheduler.compile_graph(spec)?;
    let mut binding = world.storage_binding()?;
    let bound = graph
        .bind(&mut binding)
        .map_err(|refused| refused.node.to_owned())?;
    drop(binding);
    drop(bound);
    Ok(())
}

#[test]
fn two_graphs_keep_their_writes() -> Outcome {
    let mut world = flock(4)?;
    let types = world.types().clone();
    let position = types.key_of::<Position>().ok_or(EcsError::UnknownType)?;
    let speed = types.key_of::<Speed>().ok_or(EcsError::UnknownType)?;
    // Two graphs of one world, the same rank writing two types.
    let mut step_graph = GraphSystems::new(world.id(), &types);
    step_graph.add_node_writes(NodeRank(1), &[position], &[])?;
    let mut other_graph = GraphSystems::new(world.id(), &types);
    other_graph.add_node_writes(NodeRank(1), &[speed], &[])?;
    world.prepare_systems(GraphSlot(0), &step_graph)?;
    world.prepare_systems(GraphSlot(2), &other_graph)?;
    assert!(step_writing(&mut world, false, GraphSlot(0))?);
    assert!(!step_writing(&mut world, false, GraphSlot(2))?);
    assert!(step_writing(&mut world, true, GraphSlot(2))?);
    assert!(!step_writing(&mut world, true, GraphSlot(0))?);
    Ok(())
}

/// The readers of the events `Wrapped` that `world` lists.
fn readers(world: &World) -> Result<usize, EcsError> {
    let key = world
        .types()
        .events()
        .key_of::<Wrapped>()
        .ok_or(EcsError::UnknownType)?;
    let mut count = 0_usize;
    world.event_readers(key, &mut |_, _| count += 1, &mut |_| {})?;
    Ok(count)
}

#[test]
fn recompiled_graph_leaves_no_dead_reader() -> Outcome {
    let mut world = flock(4)?;
    let types = world.types().clone();
    // A reader of its own, outside any graph: it stays.
    world.add_event_reader::<Wrapped>("test.direct")?;
    // The graph compiled again and again: each compilation builds its inbox anew.
    for _ in 0..5 {
        let compiled = compile(world.id(), &types, &[&ADVANCE, &LISTEN])?;
        world.prepare_systems(GraphSlot(0), &compiled.systems)?;
        assert_eq!(readers(&world)?, 2);
    }
    // Another graph of the world keeps its own.
    let other = compile(world.id(), &types, &[&LISTEN])?;
    world.prepare_systems(GraphSlot(2), &other.systems)?;
    assert_eq!(readers(&world)?, 3);
    // The graph no longer reads: its reader goes, the others stay.
    let without = compile(world.id(), &types, &[&ADVANCE])?;
    world.prepare_systems(GraphSlot(0), &without.systems)?;
    assert_eq!(readers(&world)?, 2);
    // Named again, the graph has one again, in the place given back.
    let again = compile(world.id(), &types, &[&ADVANCE, &LISTEN])?;
    world.prepare_systems(GraphSlot(0), &again.systems)?;
    assert_eq!(readers(&world)?, 3);
    Ok(())
}

#[test]
fn retired_reader_reads_stale() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(4)?.into_world();
    let mut machine = Machine::new(&mut runner, world, &[&ADVANCE, &LISTEN])?;
    machine.play(1)?;
    // The graph prepared again without its inbox, while the old one is still installed: the
    // node of the old inbox reads `Stale`, never the cursor of another reader.
    let world = machine.world()?;
    let types = world.types().clone();
    let without = compile(world.id(), &types, &[&ADVANCE])?;
    world.prepare_systems(GraphSlot(0), &without.systems)?;
    assert_eq!(readers(world)?, 0);
    // An event at the boundary: the old inbox is due.
    let key = types
        .events()
        .key_of::<Wrapped>()
        .ok_or(EcsError::UnknownType)?;
    world.add_event(key, &Wrapped { x: 1.0 })?;
    let error = machine.play(1).err().ok_or("the old inbox read")?;
    assert!(error.to_string().contains("ecs.stale"), "{error}");
    machine.release()?;
    Ok(())
}

#[test]
fn refused_preparation_leaves_world_unchanged() -> Outcome {
    let mut world = flock(4)?;
    let types = world.types().clone();
    let compiled = compile(world.id(), &types, &[&ADVANCE, &LISTEN])?;
    world.prepare_systems(GraphSlot(0), &compiled.systems)?;
    assert_eq!(readers(&world)?, 1);
    // The same systems built, prepared for another graph: refused, and neither its readers
    // nor its tables changed.
    assert_eq!(
        world.prepare_systems(GraphSlot(1), &compiled.systems).err(),
        Some(EcsError::BindWrongValue)
    );
    assert_eq!(readers(&world)?, 1);
    assert!(!step_writing(&mut world, false, GraphSlot(1))?);
    assert!(step_writing(&mut world, false, GraphSlot(0))?);
    Ok(())
}

#[test]
fn system_built_for_other_world_refused_when_added() -> Outcome {
    let first = flock(1)?;
    let second = World::new(first.types(), &rules())?;
    let built = WRAP.build_for(&SystemSetup::new(second.id(), second.types(), NodeRank(1)))?;
    let mut systems = GraphSystems::new(first.id(), first.types());
    assert_eq!(
        systems.add(NodeRank(1), &WRAP, &built).err(),
        Some(EcsError::BindWrongValue)
    );
    Ok(())
}

#[test]
fn replacing_a_rank_replaces_all_it_brought() -> Outcome {
    let mut world = flock(4)?;
    let types = world.types().clone();
    let setup = |rank| SystemSetup::new(world.id(), &types, NodeRank(rank));
    // A system with an inbox replaced at its rank by one without: no reader left.
    let listen = LISTEN.build_for(&setup(1))?;
    let advance = ADVANCE.build_for(&setup(1))?;
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(1), &LISTEN, &listen)?;
    systems.add(NodeRank(1), &ADVANCE, &advance)?;
    // A node that records changes replaced by a node of the template that does not: no
    // writer for it, a node built for it is refused at its binding.
    let wrap = WRAP.build_for(&setup(2))?;
    systems.add(NodeRank(2), &WRAP, &wrap)?;
    systems.add_node_writes(NodeRank(2), &[], &[])?;
    world.prepare_systems(GraphSlot(0), &systems)?;
    assert_eq!(readers(&world)?, 0);
    let runner = Runner::start(0)?;
    let mut spec = t3dd_tasks::GraphSpec { nodes: Vec::new() };
    spec.nodes.push(wrap.into_node_spec());
    let graph = runner.scheduler.compile_graph(spec)?;
    let mut binding = world.storage_binding()?;
    let refused = graph
        .bind(&mut binding)
        .err()
        .ok_or("bound without writer")?;
    drop(binding);
    assert_eq!(refused.error.code, t3dd_ecs::codes::BIND_WRONG_VALUE);
    Ok(())
}

#[test]
fn retired_writer_reads_stale() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(20)?.into_world();
    // `wrap` records changes at rank 3 of the graph installed.
    let mut machine = Machine::new(&mut runner, world, &[&ADVANCE, &STEER, &WRAP])?;
    machine.play(1)?;
    // The graph prepared again without `wrap`, while the old one is still installed: its
    // writer retired; then another graph takes its place.
    let world = machine.world()?;
    let types = world.types().clone();
    let without = compile(world.id(), &types, &[&ADVANCE])?;
    world.prepare_systems(GraphSlot(0), &without.systems)?;
    let spawn = SPAWN.build_for(&SystemSetup::new(world.id(), &types, NodeRank(7)))?;
    let mut other = GraphSystems::new(world.id(), &types);
    other.add(NodeRank(7), &SPAWN, &spawn)?;
    world.prepare_systems(GraphSlot(2), &other)?;
    // The old node of `wrap` is refused, and never writes in the writer of the other graph:
    // prepared again, that writer is still its own.
    let error = machine.play(1).err().ok_or("the old node wrote")?;
    assert!(error.to_string().contains("ecs.stale"), "{error}");
    // The step the fault left open closed, as the end of a failed lot does.
    let world = machine.world()?;
    world.abandon_step();
    world.prepare_systems(GraphSlot(2), &other)?;
    machine.release()?;
    Ok(())
}

#[test]
fn losses_of_events_never_go_down() -> Outcome {
    let mut world = flock(2)?;
    let key = world
        .types()
        .events()
        .key_of::<Wrapped>()
        .ok_or(EcsError::UnknownType)?;
    // A kept inbox that misses events: they leave the ring before it reads.
    world.run(&LISTEN)?;
    world.add_event(key, &Wrapped { x: 1.0 })?;
    for _ in 0..64 {
        world.run(&ADVANCE)?;
    }
    world.run(&LISTEN)?;
    let lost = world.status()?.events_lost;
    assert!(lost > 0);
    // Its reader retired: what it lost stays counted.
    let types = world.types().clone();
    let none = GraphSystems::new(world.id(), &types);
    world.prepare_systems(GraphSlot::TESTS, &none)?;
    assert_eq!(readers(&world)?, 0);
    assert_eq!(world.status()?.events_lost, lost);
    Ok(())
}

#[test]
fn stale_writer_refused_by_the_low_level_writes() -> Outcome {
    let mut world = flock(2)?;
    let types = world.types().clone();
    // A writer of the graph 0 taken by the low-level API, then retired by a preparation of
    // that graph that does not name it, and its place given to another.
    let old = world.add_writer(t3dd_ecs::SystemId(NodeRank(4)))?;
    let none = GraphSystems::new(world.id(), &types);
    world.prepare_systems(GraphSlot(0), &none)?;
    let new = world.add_writer(t3dd_ecs::SystemId(NodeRank(5)))?;
    // The old identity is stale for the low-level writes; the new one writes.
    assert_eq!(world.begin_writes(old, 1).err(), Some(EcsError::Stale));
    assert_eq!(
        world.write_deferred(old, 0, 0, &mut |_| ()).err(),
        Some(EcsError::Stale)
    );
    world.begin_writes(new, 1)?;
    world.write_deferred(new, 0, 0, &mut |_| ())?;
    Ok(())
}
