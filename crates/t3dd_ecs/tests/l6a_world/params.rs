//! The parameters of a system (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9): an alias, a function that receives a
//! query, a grouping; two accesses that contradict each other refused when the system is built,
//! naming both; what conflicts between two systems; the activation each declaration gives.

use t3dd_base::HasErrorCode;
use t3dd_base::test_support::Outcome;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{AccessMode, QueryState};
use t3dd_ecs::{
    AccessKey, Activation, Component, DeferredWriter, EcsError, EventInbox, Query, ReflectedValues,
    ResourceRead, SystemDecl, SystemSetup, WakeAt, codes, conflicts, system,
};
use t3dd_tasks::NodeRank;

use crate::support::{
    ADVANCE, ANNOUNCE, Clock, GREET, HEAL, Health, LISTEN, Position, STEER, Speed, Tally, WRAP,
    Wrapped, flock, populate,
};

#[system(module = "flock")]
fn twice(_moved: Query<'_, &mut Position>, _seen: Query<'_, &Position>) {}

#[system(module = "flock")]
fn two_writers(_first: &mut DeferredWriter<'_>, _second: &mut DeferredWriter<'_>) {}

#[system(module = "flock")]
fn hear_twice(mut first: EventInbox<'_, Wrapped>, mut second: EventInbox<'_, Wrapped>) {
    let _ = (first.for_each(|_| ()), second.for_each(|_| ()));
}

#[system(module = "flock")]
fn on_the_clock(clock: ResourceRead<'_, Clock>) {
    let _ = clock.step;
}

#[system(module = "flock")]
fn later(mut wake: WakeAt<'_>) {
    wake.after(4);
}

/// The system `decl` built for `world` at rank 1.
fn built(
    world: &t3dd_ecs::World,
    decl: &'static SystemDecl,
) -> Result<t3dd_ecs::BuiltSystem, EcsError> {
    decl.build_for(&SystemSetup::new(world.id(), world.types(), NodeRank(1)))
}

#[test]
fn parameters_take_an_alias_a_helper_and_a_grouping() -> Outcome {
    let mut world = flock(20)?;
    let mut positions = QueryState::<&Position>::new(world.types())?;
    let before: f32 = sum(&mut world, &mut positions)?;
    // An alias and a function that receives the query.
    world.run(&ADVANCE)?;
    let after_alias = sum(&mut world, &mut positions)?;
    assert!(after_alias > before);
    // A grouping of parameters, row by row, and the resource it writes.
    world.run(&STEER)?;
    assert!(sum(&mut world, &mut positions)? > after_alias);
    assert_eq!(world.resource::<Tally>()?.moved, 20);
    Ok(())
}

/// The sum of the places along x.
fn sum(
    world: &mut t3dd_ecs::World,
    positions: &mut QueryState<&Position>,
) -> Result<f32, EcsError> {
    let mut sum = 0.0_f32;
    world
        .query(positions, WorldVersion(0))?
        .for_each(|position| sum += position.x)?;
    Ok(sum)
}

#[test]
fn contradicting_accesses_are_refused_with_both_named() -> Outcome {
    let world = flock(1)?;
    let refused = built(&world, &TWICE).err();
    assert_eq!(
        refused,
        Some(EcsError::AccessContradiction {
            system: "flock.twice",
            ty: "flock.position",
        })
    );
    let message = refused.map(|error| error.to_string()).unwrap_or_default();
    assert!(message.contains("flock.twice") && message.contains("flock.position"));
    assert_eq!(
        refused.map(|error| error.code()),
        Some(codes::ACCESS_CONTRADICTION)
    );
    // Two inboxes of one type of event would share one reader: the second would see nothing.
    assert_eq!(
        built(&world, &HEAR_TWICE).err(),
        Some(EcsError::AccessContradiction {
            system: "flock.hear_twice",
            ty: "flock.wrapped",
        })
    );
    assert!(matches!(
        built(&world, &TWO_WRITERS),
        Err(EcsError::AccessContradiction {
            system: "flock.two_writers",
            ..
        })
    ));
    // The error of a borrow refused at run time names the system and the type, in the domain
    // of the tasks: its code and its message, on a value made here; the refusal itself is
    // tested on a node (`a_borrow_refused_is_an_access_conflict_with_the_type`, in the unit
    // tests of the crate).
    let conflict = EcsError::AccessConflict {
        system: "flock.advance",
        other: "flock.position",
    };
    assert_eq!(conflict.code().as_str(), "task.access_conflict");
    let message = conflict.to_string();
    assert!(message.contains("flock.advance") && message.contains("flock.position"));
    Ok(())
}

#[test]
fn conflicts_follow_what_is_written() -> Outcome {
    let world = flock(1)?;
    let advance = built(&world, &ADVANCE)?;
    let wrap = built(&world, &WRAP)?;
    let listen = built(&world, &LISTEN)?;
    let announce = built(&world, &ANNOUNCE)?;
    let position = world
        .types()
        .key_of::<Position>()
        .ok_or(EcsError::UnknownType)?;
    // `advance` writes the places, `wrap` reads them: ordered.
    assert!(conflicts(&advance.accesses, &wrap.accesses));
    assert!(conflicts(&wrap.accesses, &advance.accesses));
    // An inbox and an outbox of the same event, two writers of deferred changes: never.
    assert!(!conflicts(&listen.accesses, &announce.accesses));
    assert!(!conflicts(&wrap.accesses, &announce.accesses));
    assert!(
        advance
            .accesses
            .iter()
            .any(|access| access.key == AccessKey::Component(position)
                && access.mode == AccessMode::Write)
    );
    assert!(wrap.accesses.is_structural());
    // The scheduler orders by the same keys: the places written by one, read by the other.
    let advance_set = advance.accesses.to_access_set();
    let wrap_set = wrap.accesses.to_access_set();
    assert!(
        advance_set
            .writes()
            .iter()
            .any(|key| wrap_set.reads().contains(key))
    );
    Ok(())
}

#[test]
fn every_activation_comes_from_what_is_declared() -> Outcome {
    let world = flock(1)?;
    assert_eq!(built(&world, &ADVANCE)?.activation, Activation::Always);
    assert_eq!(built(&world, &LISTEN)?.activation, Activation::OnChange);
    assert_eq!(built(&world, &GREET)?.activation, Activation::OnChange);
    assert_eq!(
        built(&world, &ON_THE_CLOCK)?.activation,
        Activation::EveryStep
    );
    assert_eq!(built(&world, &LATER)?.activation, Activation::AtDeadline);
    Ok(())
}

#[test]
fn rows_added_come_from_the_log_once_each() -> Outcome {
    let mut world = flock(3)?;
    world.run(&GREET)?;
    let greeted = |world: &t3dd_ecs::World| -> Result<u64, EcsError> {
        Ok(world.resource::<Tally>()?.greeted)
    };
    let first = greeted(&world)?;
    // Two movers made; one given its speed after it was made; one made, then destroyed.
    populate(&mut world, 2)?;
    let late = world.create_now(&mut ReflectedValues(&[(
        Position::DECL,
        &Position::default(),
    )]))?;
    world.insert_now(late, Speed::default())?;
    let gone = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed::default())]))?;
    world.destroy_now(gone)?;
    // Three, not six: the log is read from where the first run stopped.
    world.run(&GREET)?;
    assert_eq!(greeted(&world)? - first, 3);
    // Nothing added since its last run: it counts nothing more.
    world.run(&GREET)?;
    assert_eq!(greeted(&world)? - first, 3);
    assert_eq!(world.resource::<Tally>()?.lost, 0);
    Ok(())
}

#[test]
fn rows_added_and_a_write_of_the_same_type_are_admitted() -> Outcome {
    let mut world = flock(2)?;
    // `RowsAdded<Health>` wakes the system without reading `Health`: the query that writes it
    // contradicts nothing.
    world.run(&HEAL)?;
    let healed = world.create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
    world.run(&HEAL)?;
    let mut healths = QueryState::<&Health>::new(world.types())?;
    let health = world.query(&mut healths, WorldVersion(0))?.get(healed)?.0;
    assert_eq!(health, 10);
    Ok(())
}
