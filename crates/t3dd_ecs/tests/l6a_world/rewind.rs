//! What a run dropped leaves (docs/design/ecs.md amendment 24 points 14 to 19): a run alone
//! that fails keeps the queues of the events as they were, up to `retention_steps` in a row;
//! a plan that was not due keeps nothing to take back; an abandon keeps the nodes before the
//! last point of application of its step, and takes back those after it; the losses of a
//! reader are never given back; the step that fails, the abandon and the step after it
//! allocate nothing.

use core::sync::atomic::Ordering;
use t3dd_base::test_support::Outcome;
use t3dd_ecs::{EcsError, GraphSlot, GraphSystems, SystemDecl, codes};

use crate::runner::{Machine, Runner};
use crate::support::{
    ADVANCE, BLOOM, COLLAPSE, CRUMBLE, HEAR_MEASURED, HEAR_MEASURED_FAILS, HEAR_RETIRED,
    HEAR_RETIRED_FAILS, HERALD, Health, LISTEN, SNAG, SNAG_FAILS, SPROUT, STALL, STALL_AFTER_QUIET,
    STALL_AFTER_QUIET_FAILS, STALL_FAILS, Wrapped, flock, heard, lose_one_then_fail, page_rules,
    readers, rows_of, wrapped,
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
        // A system run alone fails, a parallel one or an exclusive one, as many times in a row
        // as the world keeps queues: the queues do not turn, and the event is still read,
        // nothing lost.
        for _ in 0..page_rules().events_retention_steps {
            assert_eq!(world.run_system_alone(system).err(), Some(EcsError::Full));
        }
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
    assert_eq!(rows_of::<Health>(machine.world()?)?, 1);
    // A step in which it is planned but has nothing to do, abandoned for another node.
    SNAG_FAILS.store(true, Ordering::Release);
    machine.play_failing(1, codes::FULL)?;
    machine.world()?.abandon_step();
    // The next step takes nothing back: it still has nothing to do.
    machine.play(1)?;
    assert_eq!(rows_of::<Health>(machine.world()?)?, 1);
    machine.release()?;
    Ok(())
}

/// The allocations of a round, each measured: an event; a step whose inbox reads it, keeps
/// its reader, then fails; the abandon that gives the reader back; the step after it, which
/// takes it back and reads the event again.
fn round(machine: &mut Machine<'_>) -> Outcome<(u64, u64, u64)> {
    let key = wrapped(machine.world()?)?;
    let read = heard(machine.world()?)?;
    machine.world()?.add_event(key, &Wrapped { x: 2.0 })?;
    HEAR_MEASURED_FAILS.store(true, Ordering::Release);
    let mut failed = Ok(());
    let in_failed =
        allocation_counter::measure(|| failed = machine.play_failing(1, codes::FULL)).count_total;
    failed?;
    let world = machine.world()?;
    let in_abandon = allocation_counter::measure(|| world.abandon_step()).count_total;
    let mut again = Ok(());
    let in_again = allocation_counter::measure(|| again = machine.play(1)).count_total;
    again?;
    assert_eq!(heard(machine.world()?)?, read + 1);
    Ok((in_failed, in_abandon, in_again))
}

#[test]
fn giving_back_allocates_nothing() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(0)?.into_world();
    let mut machine = Machine::new(&mut runner, world, &[&HEAR_MEASURED])?;
    // Zero workers: every node of the lot runs on this thread. The first rounds make the room
    // of the queues of the events and of the lanes, and name the code of the fault once; past
    // them, the step that fails, the abandon that gives back and the step that takes back and
    // reads again allocate nothing.
    for _ in 0..3 {
        round(&mut machine)?;
    }
    for _ in 0..3 {
        assert_eq!(round(&mut machine)?, (0, 0, 0));
    }
    machine.release()?;
    Ok(())
}

#[test]
fn abandon_keeps_the_nodes_before_the_point_applied() -> Outcome {
    let mut runner = Runner::start(0)?;
    let mut world = flock(1)?.into_world();
    let reader = world.add_event_reader::<Wrapped>("test.direct")?;
    // `simulate`: the herald sends an event and the sprout makes an entity, both at their
    // first run; the point after them applies both. `react`: the bloom makes an entity at its
    // first run, then a system fails, before the point after them.
    let mut machine =
        Machine::with_phases(&mut runner, world, &[&HERALD, &SPROUT], &[&BLOOM, &STALL])?;
    STALL_FAILS.store(true, Ordering::Release);
    machine.play_failing(1, codes::FULL)?;
    machine.world()?.abandon_step();
    // The next step: the nodes before the point applied keep their run, and make neither the
    // entity nor the event again; the bloom, after it, is taken back and makes its entity
    // again, which its abandoned run had only recorded.
    machine.play(1)?;
    let world = machine.world()?;
    assert_eq!(rows_of::<Health>(world)?, 2);
    assert_eq!(world.event_inbox::<Wrapped>(reader)?.for_each(|_| {}), 1);
    assert_eq!(world.status()?.events_lost, 0);
    machine.release()?;
    Ok(())
}

#[test]
fn abandon_keeps_the_nodes_before_a_quiet_point() -> Outcome {
    let mut runner = Runner::start(0)?;
    let world = flock(0)?.into_world();
    let key = wrapped(&world)?;
    // `simulate`: an inbox, which records nothing; the point after it has nothing to apply.
    // `react`: a system fails, before the point after it.
    let mut machine = Machine::with_phases(&mut runner, world, &[&LISTEN], &[&STALL_AFTER_QUIET])?;
    machine.world()?.add_event(key, &Wrapped { x: 1.0 })?;
    STALL_AFTER_QUIET_FAILS.store(true, Ordering::Release);
    machine.play_failing(1, codes::FULL)?;
    machine.world()?.abandon_step();
    // The inbox, before the quiet point, keeps its run: the next step does not read the
    // event again.
    machine.play(1)?;
    assert_eq!(heard(machine.world()?)?, 1);
    machine.release()?;
    Ok(())
}

#[test]
fn failed_runs_in_a_row_turn_the_queues_past_their_bound() -> Outcome {
    let mut world = flock(0)?;
    let key = wrapped(&world)?;
    world.run(&LISTEN)?;
    let bound = usize::try_from(page_rules().events_retention_steps)? + 1;
    let sent = 8_u64;
    for _ in 0..sent {
        world.add_event(key, &Wrapped { x: 1.0 })?;
        assert_eq!(world.run_system_alone(&CRUMBLE).err(), Some(EcsError::Full));
        // No queue ever holds more than the events of its bound of steps.
        let mut longest = 0_usize;
        world.event_readers(key, &mut |_, _| {}, &mut |length| {
            longest = longest.max(length);
        })?;
        assert!(longest <= bound, "{longest} events in one queue");
    }
    // The oldest were lost, and counted: what is read and what is lost make what was sent.
    world.run(&LISTEN)?;
    let lost = world.status()?.events_lost;
    assert!(lost > 0);
    assert_eq!(heard(&world)? + lost, sent);
    Ok(())
}

#[test]
fn losses_are_never_given_back() -> Outcome {
    let mut world = flock(0)?;
    // It finds the event lost, then fails: the loss stays counted.
    lose_one_then_fail(&mut world, &HEAR_RETIRED, &HEAR_RETIRED_FAILS)?;
    assert_eq!(world.status()?.events_lost, 1);
    // Its reader retired before its run is played again: the total never goes down.
    let mut world = world.into_world();
    let types = world.types().clone();
    let none = GraphSystems::new(world.id(), &types);
    world.prepare_systems(GraphSlot::TESTS, &none)?;
    assert_eq!(readers(&world)?, 0);
    assert_eq!(world.status()?.events_lost, 1);
    Ok(())
}
