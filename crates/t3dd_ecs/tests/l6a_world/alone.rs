//! The systems run alone (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9, precision 24 point 12): a run alone adds its
//! readers and its writer without retiring those of the others; a `TestWorld` has its own graph;
//! a run alone that fails drops only its own deferred changes; a system run alone never shares
//! the writer of a node of a graph bound. A run that fails, alone or in a step abandoned, is
//! made again from the state before it, its events read again, those of the step before
//! included, its losses counted once, even by a graph built again (`011-api-publique.md` precision
//! 24 points 14 to 17); a run refused never takes back the one before it.

use core::sync::atomic::{AtomicBool, Ordering};
use t3dd_base::test_support::Outcome;
use t3dd_ecs::{EcsError, SystemDecl, codes};
use t3dd_tasks::NodeRank;

use crate::runner::{Machine, Runner};
use crate::support::{
    ADVANCE, CRUMBLE, FALTER, FALTER_ALONE_FAILS, FALTER_IN_GRAPH, FALTER_IN_GRAPH_FAILS, HEAR,
    HEAR_ALONE_FAILS, HEAR_BEHIND, HEAR_BEHIND_FAILS, HEAR_IN_GRAPH, HEAR_IN_GRAPH_FAILS,
    HEAR_LATE, HEAR_LATE_FAILS, HEAR_RELOADED, HEAR_RELOADED_FAILS, HERALD, Health, LISTEN, MIRROR,
    SPAWN, STEER, WRAP, Wrapped, flock, heard, lose_one_then_fail, populate, rows_of, wrapped,
};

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
    // A creation left waiting at rank 0; then a system at rank 1 that records a creation and
    // fails during its run: only its own is dropped.
    world.run_system_alone(&SPAWN)?;
    assert_eq!(
        world.run_system_alone_at(&CRUMBLE, NodeRank(1)).err(),
        Some(EcsError::Full)
    );
    world.write_queued_now()?;
    assert_eq!(rows_of::<Health>(&mut world)?, 1);
    Ok(())
}

#[test]
fn refused_run_alone_keeps_the_changes_before() -> Outcome {
    let mut world = flock(0)?;
    world.run_system_alone(&SPAWN)?;
    // The same rank, its writer still waiting for the point of application: refused at its
    // plan, and the changes of the first run stay.
    assert_eq!(world.run_system_alone(&SPAWN).err(), Some(EcsError::Busy));
    world.write_queued_now()?;
    assert_eq!(rows_of::<Health>(&mut world)?, 1);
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
    assert_eq!(rows_of::<Health>(world)?, 1);
    machine.release()?;
    Ok(())
}

#[test]
fn failed_run_alone_runs_again() -> Outcome {
    let mut world = flock(1)?;
    FALTER_ALONE_FAILS.store(true, Ordering::Release);
    // A system woken on change fails: its creation dropped, the state of its node taken back.
    assert_eq!(world.run(&FALTER).err(), Some(EcsError::Full));
    assert_eq!(rows_of::<Health>(&mut world)?, 0);
    // Nothing changed since: it runs again all the same, and its creation is made.
    world.run(&FALTER)?;
    assert_eq!(rows_of::<Health>(&mut world)?, 1);
    // Once it ran, nothing changed: it does not run.
    world.run(&FALTER)?;
    assert_eq!(rows_of::<Health>(&mut world)?, 1);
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
    assert_eq!(rows_of::<Health>(&mut world)?, 2);
    // No speed added since: nothing is made twice.
    world.run(&MIRROR)?;
    assert_eq!(rows_of::<Health>(&mut world)?, 2);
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

/// A machine of a flock without a mover whose graph runs `system` alone; two events `Wrapped`
/// sent, then a step in which `system` reads them and fails (`fails` raised), abandoned.
fn two_heard_then_abandoned<'r>(
    runner: &'r mut Runner,
    system: &'static SystemDecl,
    fails: &AtomicBool,
) -> Outcome<Machine<'r>> {
    let world = flock(0)?.into_world();
    let mut machine = Machine::new(runner, world, &[system])?;
    let key = wrapped(machine.world()?)?;
    machine.world()?.add_event(key, &Wrapped { x: 1.0 })?;
    machine.world()?.add_event(key, &Wrapped { x: 2.0 })?;
    fails.store(true, Ordering::Release);
    machine.play_failing(1, codes::FULL)?;
    machine.world()?.abandon_step();
    Ok(machine)
}

#[test]
fn abandoned_step_reads_its_events_again() -> Outcome {
    let mut runner = Runner::start(0)?;
    // The step reads the two events, then fails: abandoned, its inbox goes back before them.
    let mut machine = two_heard_then_abandoned(&mut runner, &HEAR_IN_GRAPH, &HEAR_IN_GRAPH_FAILS)?;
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
    machine.play_failing(1, codes::FULL)?;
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
    let mut machine = two_heard_then_abandoned(&mut runner, &HEAR_RELOADED, &HEAR_RELOADED_FAILS)?;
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
    // It finds the event lost, then fails: its cursor comes back no further than the oldest
    // event kept, so its run played again does not count the loss twice.
    lose_one_then_fail(&mut world, &HEAR_BEHIND, &HEAR_BEHIND_FAILS)?;
    // Run again, it does not meet the loss again: counted once.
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
    machine.play_failing(1, codes::FULL)?;
    machine.world()?.abandon_step();
    assert_eq!(rows_of::<Health>(machine.world()?)?, 0);
    // Nothing changed since: the system runs again in the next step, and its creation is made.
    machine.play(1)?;
    assert_eq!(rows_of::<Health>(machine.world()?)?, 1);
    machine.release()?;
    Ok(())
}
