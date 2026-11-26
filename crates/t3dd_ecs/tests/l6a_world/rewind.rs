//! What a run dropped leaves (docs/design/ecs.md amendment 24 points 14 to 16): a run alone
//! that fails keeps the queues of the events as they were; a plan that was not due keeps
//! nothing to take back; giving back, at an abandon and at the step after it, allocates
//! nothing.

use core::sync::atomic::Ordering;
use t3dd_ecs::{EcsError, SystemDecl, codes};

use crate::runner::{Machine, Runner};
use crate::support::{
    ADVANCE, COLLAPSE, CRUMBLE, HEAR_MEASURED, HEAR_MEASURED_FAILS, LISTEN, Outcome, SNAG,
    SNAG_FAILS, SPROUT, Wrapped, flock, healths, heard, wrapped,
};

#[test]
fn failed_run_alone_keeps_the_queues_of_the_events() -> Outcome {
    let failing: [&'static SystemDecl; 2] = [&CRUMBLE, &COLLAPSE];
    for system in failing {
        let mut world = flock(0)?;
        let key = wrapped(&world)?;
        // A kept inbox, then an event, then a step that turns the queues: the event is in the
        // oldest queue kept.
        world.run(&LISTEN)?;
        world.add_event(key, &Wrapped { x: 1.0 })?;
        world.run_system_alone(&ADVANCE)?;
        // A system run alone fails, a parallel one or an exclusive one: the queues do not turn,
        // and the event is still read, nothing lost.
        assert_eq!(world.run_system_alone(system).err(), Some(EcsError::Full));
        world.run(&LISTEN)?;
        assert_eq!(heard(&world)?, 1, "{}", system.name);
        assert_eq!(world.status()?.events_lost, 0, "{}", system.name);
    }
    Ok(())
}

#[test]
fn plan_not_due_in_an_abandoned_step_takes_nothing_back() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(1)?.into_world();
    let mut machine = Machine::new(&mut runner, world, &[&SPROUT, &SNAG])?;
    // Its first run makes one entity.
    machine.play(1)?;
    assert_eq!(healths(machine.world()?)?, 1);
    // A step in which it is planned but has nothing to do, abandoned for another node.
    SNAG_FAILS.store(true, Ordering::Release);
    machine.play_failing(1, codes::FULL)?;
    machine.world()?.abandon_step();
    // The next step takes nothing back: it still has nothing to do.
    machine.play(1)?;
    assert_eq!(healths(machine.world()?)?, 1);
    machine.release()?;
    Ok(())
}

/// The allocations of a round: an event; a step whose inbox reads it, keeps its reader, then
/// fails; then, measured, the abandon that gives the reader back and the step after it, which
/// takes it back and reads the event again.
fn round(machine: &mut Machine<'_>) -> Result<(u64, u64), Box<dyn std::error::Error>> {
    let key = wrapped(machine.world()?)?;
    let read = heard(machine.world()?)?;
    machine.world()?.add_event(key, &Wrapped { x: 2.0 })?;
    HEAR_MEASURED_FAILS.store(true, Ordering::Release);
    machine.play_failing(1, codes::FULL)?;
    let world = machine.world()?;
    let in_abandon = allocation_counter::measure(|| world.abandon_step()).count_total;
    let mut again = Ok(());
    let in_again = allocation_counter::measure(|| {
        again = machine.play(1).map_err(|error| error.to_string());
    })
    .count_total;
    again?;
    assert_eq!(heard(machine.world()?)?, read + 1);
    Ok((in_abandon, in_again))
}

#[test]
fn giving_back_allocates_nothing() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(0)?.into_world();
    let mut machine = Machine::new(&mut runner, world, &[&HEAR_MEASURED])?;
    // Zero workers: every node of the lot runs on this thread. The first rounds make the room
    // of the queues of the events and of the lanes; past them, the abandon that gives back and
    // the step that takes back and reads again allocate nothing. (The step that fails is not
    // measured: the scheduler names its fault, on the path of a failed run only; its inbox
    // keeps its reader as every step's does, measured in the step after.)
    for _ in 0..3 {
        round(&mut machine)?;
    }
    for _ in 0..3 {
        assert_eq!(round(&mut machine)?, (0, 0));
    }
    machine.release()?;
    Ok(())
}
