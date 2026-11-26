//! The systems run alone (docs/design/ecs.md §3.9, amendment 24 point 12): a run alone adds its
//! readers and its writer without retiring those of the others; a `TestWorld` has its own graph;
//! a run alone that fails drops only its own deferred changes; a system run alone never shares
//! the writer of a node of a graph bound.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{EcsError, EventKey, World};
use t3dd_tasks::NodeRank;

use crate::runner::{Machine, Runner};
use core::sync::atomic::Ordering;

use crate::support::{
    ADVANCE, FALTER, FALTER_ALONE_FAILS, FALTER_IN_GRAPH, FALTER_IN_GRAPH_FAILS, Health, LISTEN,
    Outcome, SPAWN, STEER, Tally, WRAP, Wrapped, flock,
};

/// The key of the events `Wrapped`.
fn wrapped(world: &World) -> Result<EventKey, EcsError> {
    world
        .types()
        .events()
        .key_of::<Wrapped>()
        .ok_or(EcsError::UnknownType)
}

/// The events `Wrapped` the inboxes heard.
fn heard(world: &World) -> Result<u64, EcsError> {
    Ok(world.resource::<Tally>()?.heard)
}

/// The entities that have a health.
fn healths(world: &mut World) -> Result<u32, EcsError> {
    let mut all = QueryState::<&Health>::new(world.types())?;
    let mut count = 0_u32;
    world
        .query(&mut all, WorldVersion(0))?
        .for_each(|_| count += 1)?;
    Ok(count)
}

#[test]
fn runs_alone_keep_the_readers_of_the_others() -> Outcome {
    let mut world = flock(4)?;
    let key = wrapped(&world)?;
    // A system kept by the test world, then a system run alone on the same world, between two
    // events: the kept inbox hears both, and is never refused.
    world.run(&LISTEN)?;
    world.add_event(key, &Wrapped { x: 1.0 })?;
    world.run_system_alone(&ADVANCE)?;
    world.add_event(key, &Wrapped { x: 2.0 })?;
    world.run(&LISTEN)?;
    assert_eq!(heard(&world)?, 2);
    // Two systems run alone at two ranks, one of them with an inbox: built again at each run,
    // it goes on with the reader of its rank, and hears what was sent between its runs.
    world.run_system_alone(&LISTEN)?;
    world.add_event(key, &Wrapped { x: 3.0 })?;
    world.run_system_alone_at(&ADVANCE, NodeRank(1))?;
    world.add_event(key, &Wrapped { x: 4.0 })?;
    world.run_system_alone(&LISTEN)?;
    assert_eq!(heard(&world)?, 4);
    Ok(())
}

#[test]
fn failed_run_alone_drops_only_its_own_changes() -> Outcome {
    let mut world = flock(0)?;
    world.run_system_alone(&SPAWN)?;
    // The same rank, its writer still waiting for the point of application: refused, and the
    // changes of the first run stay.
    assert_eq!(world.run_system_alone(&SPAWN).err(), Some(EcsError::Busy));
    world.write_queued_now()?;
    assert_eq!(healths(&mut world)?, 1);
    Ok(())
}

#[test]
fn system_alone_never_shares_the_writer_of_a_graph() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(20)?.into_world();
    // `wrap` records changes at rank 3 of the graph bound.
    let mut machine = Machine::new(&mut runner, world, &[&ADVANCE, &STEER, &WRAP])?;
    machine.play(1)?;
    // A system run alone at the same rank, its changes left waiting: the node of the graph
    // keeps its own writer, and the step plays.
    machine.world()?.run_system_alone_at(&SPAWN, NodeRank(3))?;
    machine.play(1)?;
    let world = machine.world()?;
    world.write_queued_now()?;
    assert_eq!(healths(world)?, 1);
    machine.release()?;
    Ok(())
}

#[test]
fn failed_run_alone_runs_again() -> Outcome {
    let mut world = flock(1)?;
    FALTER_ALONE_FAILS.store(true, Ordering::Release);
    // A system woken on change fails: its creation dropped, the state of its node taken back.
    assert_eq!(world.run(&FALTER).err(), Some(EcsError::Full));
    assert_eq!(healths(&mut world)?, 0);
    // Nothing changed since: it runs again all the same, and its creation is made.
    world.run(&FALTER)?;
    assert_eq!(healths(&mut world)?, 1);
    // Once it ran, nothing changed: it does not run.
    world.run(&FALTER)?;
    assert_eq!(healths(&mut world)?, 1);
    Ok(())
}

#[test]
fn abandoned_step_runs_its_systems_again() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(1)?.into_world();
    let mut machine = Machine::new(&mut runner, world, &[&FALTER_IN_GRAPH])?;
    FALTER_IN_GRAPH_FAILS.store(true, Ordering::Release);
    // The step fails: abandoned, as the end of a failed lot does.
    assert!(machine.play(1).is_err());
    machine.world()?.abandon_step();
    assert_eq!(healths(machine.world()?)?, 0);
    // Nothing changed since: the system runs again in the next step, and its creation is made.
    machine.play(1)?;
    assert_eq!(healths(machine.world()?)?, 1);
    machine.release()?;
    Ok(())
}
