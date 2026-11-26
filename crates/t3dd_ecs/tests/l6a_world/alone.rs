//! The systems run alone (docs/design/ecs.md §3.9, amendment 24 point 12): a run alone adds its
//! readers and its writer without retiring those of the others; a `TestWorld` has its own graph;
//! a run alone that fails drops only its own deferred changes; a system run alone never shares
//! the writer of a node of a graph bound. A run that fails, alone or in a step abandoned, is
//! made again from the state before it, its events read again, those of the step before
//! included, its losses counted once, even by a graph built again (points 14 to 16); a run
//! refused never takes back the one before it.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{EcsError, EventKey, World};
use t3dd_tasks::NodeRank;

use crate::runner::{Machine, Runner};
use core::sync::atomic::Ordering;

use crate::support::{
    ADVANCE, FALTER, FALTER_ALONE_FAILS, FALTER_IN_GRAPH, FALTER_IN_GRAPH_FAILS, HEAR,
    HEAR_ALONE_FAILS, HEAR_BEHIND, HEAR_BEHIND_FAILS, HEAR_IN_GRAPH, HEAR_IN_GRAPH_FAILS,
    HEAR_LATE, HEAR_LATE_FAILS, HEAR_RELOADED, HEAR_RELOADED_FAILS, HERALD, Health, LISTEN, MIRROR,
    Outcome, SPAWN, STEER, Tally, WRAP, Wrapped, flock, populate,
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
fn refused_run_keeps_the_run_before() -> Outcome {
    let mut world = flock(0)?;
    // Its first run starts the log where it is; two speeds added after.
    world.run(&MIRROR)?;
    populate(&mut world, 2)?;
    // Its next run sees the two speeds added, and records two creations.
    world.run_alone_at(&MIRROR, NodeRank(0))?;
    // Run again before they are made: refused, and its node keeps what the run before saw.
    assert_eq!(
        world.run_alone_at(&MIRROR, NodeRank(0)).err(),
        Some(EcsError::Busy)
    );
    world.write_queued_now()?;
    assert_eq!(healths(&mut world)?, 2);
    // No speed added since: nothing is made twice.
    world.run(&MIRROR)?;
    assert_eq!(healths(&mut world)?, 2);
    Ok(())
}

#[test]
fn failed_run_alone_reads_its_events_again() -> Outcome {
    let mut world = flock(0)?;
    let key = wrapped(&world)?;
    // Its first run makes its reader, which hears what is sent after it.
    world.run(&HEAR)?;
    world.add_event(key, &Wrapped { x: 1.0 })?;
    world.add_event(key, &Wrapped { x: 2.0 })?;
    // It reads the two events, then fails: its inbox goes back before them.
    HEAR_ALONE_FAILS.store(true, Ordering::Release);
    assert_eq!(world.run(&HEAR).err(), Some(EcsError::Full));
    assert_eq!(heard(&world)?, 0);
    // Run again, it reads them again.
    world.run(&HEAR)?;
    assert_eq!(heard(&world)?, 2);
    Ok(())
}

#[test]
fn abandoned_step_reads_its_events_again() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(0)?.into_world();
    let mut machine = Machine::new(&mut runner, world, &[&HEAR_IN_GRAPH])?;
    let key = wrapped(machine.world()?)?;
    machine.world()?.add_event(key, &Wrapped { x: 1.0 })?;
    machine.world()?.add_event(key, &Wrapped { x: 2.0 })?;
    // The step reads the two events, then fails: abandoned, its inbox goes back before them.
    HEAR_IN_GRAPH_FAILS.store(true, Ordering::Release);
    assert!(machine.play(1).is_err());
    machine.world()?.abandon_step();
    assert_eq!(heard(machine.world()?)?, 0);
    // The next step reads them again.
    machine.play(1)?;
    assert_eq!(heard(machine.world()?)?, 2);
    machine.release()?;
    Ok(())
}

#[test]
fn abandoned_step_keeps_the_events_of_the_step_before() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(1)?.into_world();
    let mut machine = Machine::new(&mut runner, world, &[&HERALD, &HEAR_LATE])?;
    // Step k: the herald sends one event, ranged at the end of the step, after the inbox read.
    machine.play(1)?;
    assert_eq!(heard(machine.world()?)?, 0);
    // Step k+1: the inbox reads it, then fails; the step is abandoned.
    HEAR_LATE_FAILS.store(true, Ordering::Release);
    assert!(machine.play(1).is_err());
    machine.world()?.abandon_step();
    // Step k+2: the queue of step k was kept, with the default of two queues: read again,
    // nothing lost.
    machine.play(1)?;
    assert_eq!(heard(machine.world()?)?, 1);
    assert_eq!(machine.world()?.status()?.events_lost, 0);
    machine.release()?;
    Ok(())
}

#[test]
fn graph_prepared_again_reads_the_events_of_an_abandoned_step() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(0)?.into_world();
    let mut machine = Machine::new(&mut runner, world, &[&HEAR_RELOADED])?;
    let key = wrapped(machine.world()?)?;
    machine.world()?.add_event(key, &Wrapped { x: 1.0 })?;
    machine.world()?.add_event(key, &Wrapped { x: 2.0 })?;
    HEAR_RELOADED_FAILS.store(true, Ordering::Release);
    assert!(machine.play(1).is_err());
    machine.world()?.abandon_step();
    // The graph is built and prepared again before any plan: its new node takes the same
    // reader, given back at the abandon, and reads the two events again.
    machine.rebuild(&[&HEAR_RELOADED])?;
    machine.play(1)?;
    assert_eq!(heard(machine.world()?)?, 2);
    machine.release()?;
    Ok(())
}

#[test]
fn failed_run_counts_its_losses_once() -> Outcome {
    let mut world = flock(0)?;
    let key = wrapped(&world)?;
    world.run(&HEAR_BEHIND)?;
    world.add_event(key, &Wrapped { x: 1.0 })?;
    // Two steps of another system: the queue of the event is gone, the reader behind it.
    world.run_system_alone(&ADVANCE)?;
    world.run_system_alone(&ADVANCE)?;
    // It finds the event lost, then fails: its losses are given back with its cursor.
    HEAR_BEHIND_FAILS.store(true, Ordering::Release);
    assert_eq!(world.run(&HEAR_BEHIND).err(), Some(EcsError::Full));
    // Run again, it finds the same loss, counted once.
    world.run(&HEAR_BEHIND)?;
    assert_eq!(world.status()?.events_lost, 1);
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
