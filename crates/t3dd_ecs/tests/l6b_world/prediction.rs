//! What a system `predicted` sees and writes where the entities are predicted (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md
//! §3.17.1, `006-systemes-ressources-et-couts.md` precision 24 points 34 and 35 (d)): in a resimulation in the scope `marked`
//! and in a world whose authority is elsewhere, its queries that write keep the entities
//! predicted there, those that only read see the whole world; and the filter of the engine
//! takes no place of the author's.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::{
    AuthorityCheck, Component, EcsError, Predicted, ReflectedValues, SystemSetup, TestWorld,
};
use t3dd_tasks::NodeRank;

use crate::runner::{Machine, Runner, Shape};
use crate::support::{
    BUMP, Body, GAUGE, Gauge0, Gauge1, Gauge2, Gauge3, Gauge4, Gauge5, Gauge6, Gauge7, Health,
    Idle, MARK, OVERGAUGE, Probe, Wall, create, duel, values,
};

/// A world of four bodies predicted here, two whose switch `Predicted` is off (marked
/// `Idle`), three players received with their health and without `Predicted`, and three walls
/// of the scenery.
fn scene() -> Outcome<TestWorld> {
    let mut world = duel()?;
    let switch = world
        .types()
        .key_of::<Predicted>()
        .ok_or(EcsError::UnknownType)?;
    let body = Body { x: 0.0 };
    create(
        &mut world,
        4,
        &[(Body::DECL, &body), (Predicted::DECL, &Predicted)],
    )?;
    let idle = create(
        &mut world,
        2,
        &[
            (Body::DECL, &body),
            (Predicted::DECL, &Predicted),
            (Idle::DECL, &Idle(0)),
        ],
    )?;
    for entity in idle {
        world.set_enabled_now(entity, switch, false)?;
    }
    create(
        &mut world,
        3,
        &[(Body::DECL, &body), (Health::DECL, &Health(1))],
    )?;
    create(&mut world, 3, &[(Wall::DECL, &Wall { x: 0.0 })])?;
    Ok(world)
}

/// How many bodies of `world` are at each place: those moved to `6`, those left at `0`.
fn moved(world: &mut t3dd_ecs::World) -> Result<(usize, usize), EcsError> {
    let bodies = values::<Body>(world)?;
    let at = |place: f32| bodies.iter().filter(|body| body.x == place).count();
    Ok((at(6.0), at(0.0)))
}

#[test]
fn a_predicted_system_reads_the_unpredicted_world() -> Outcome {
    // In a world whose authority is elsewhere: it writes the four bodies predicted here, by
    // what it read of the whole world (three walls, three players received); a write by handle
    // of a body switched off or received is refused, the switch named; the players received
    // are read by their handles as by the walk.
    let mut remote = scene()?;
    remote.set_authority_check(AuthorityCheck::Remote)?;
    remote.run(&BUMP)?;
    assert_eq!(moved(&mut remote)?, (4, 5));
    assert_eq!(
        *remote.resource::<Probe>()?,
        Probe {
            seen: 6,
            found: 3,
            refused: 5,
        }
    );
    // In the resimulation of a track in the scope `marked`, played by the graph of the step:
    // the same.
    let mut runner = Runner::start(0)?;
    let bump = [&BUMP];
    let resim = Shape {
        resim: true,
        ..Shape::of(&bump)
    };
    let mut machine = Machine::with_shape(&mut runner, scene()?.into_world(), resim)?;
    machine.play(1)?;
    let world = machine.world()?;
    assert_eq!(moved(world)?, (4, 5));
    assert_eq!(
        *world.resource::<Probe>()?,
        Probe {
            seen: 6,
            found: 3,
            refused: 5,
        }
    );
    machine.release()?;
    // Its own authority, out of a resimulation: every body, every write by handle.
    let mut here = scene()?;
    here.run(&BUMP)?;
    assert_eq!(moved(&mut here)?, (9, 0));
    assert_eq!(
        *here.resource::<Probe>()?,
        Probe {
            seen: 6,
            found: 3,
            refused: 0,
        }
    );
    Ok(())
}

#[test]
fn a_query_of_eight_filters_is_admitted_everywhere() -> Outcome {
    let world = duel()?;
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    let everywhere = [
        setup,
        setup.with_resim(true),
        setup.with_authority(AuthorityCheck::Remote),
    ];
    // Eight filters of the author: the filter of the engine takes a place of its own.
    for setup in everywhere {
        GAUGE.build_for(&setup)?;
    }
    // Nine: refused alike, on the authority, in a resimulation and on a client, by a message
    // that speaks of the author's filters only.
    let refusals: Vec<Option<EcsError>> = everywhere
        .iter()
        .map(|setup| OVERGAUGE.build_for(setup).err())
        .collect();
    let first = refusals.first().cloned().flatten();
    assert!(
        matches!(first, Some(EcsError::QueryTooManyFiltered { .. })),
        "{refusals:?}"
    );
    assert!(refusals.iter().all(|refusal| *refusal == first));
    let message = first.map(|error| error.to_string()).unwrap_or_default();
    assert!(!message.to_lowercase().contains("predicted"), "{message}");
    Ok(())
}

/// A world of two bodies predicted here, two whose switch `Predicted` is off and two received
/// without it, each with the eight marks the filters of `GAUGE` test.
fn gauged() -> Outcome<TestWorld> {
    let mut world = duel()?;
    let switch = world
        .types()
        .key_of::<Predicted>()
        .ok_or(EcsError::UnknownType)?;
    let marks: [(&'static t3dd_ecs::ComponentDecl, &dyn t3dd_reflect::Reflect); 9] = [
        (Body::DECL, &Body { x: 0.0 }),
        (Gauge0::DECL, &Gauge0(0)),
        (Gauge1::DECL, &Gauge1(0)),
        (Gauge2::DECL, &Gauge2(0)),
        (Gauge3::DECL, &Gauge3(0)),
        (Gauge4::DECL, &Gauge4(0)),
        (Gauge5::DECL, &Gauge5(0)),
        (Gauge6::DECL, &Gauge6(0)),
        (Gauge7::DECL, &Gauge7(0)),
    ];
    let mut predicted = marks.to_vec();
    predicted.push((Predicted::DECL, &Predicted));
    for at in 0..4_u32 {
        let made = world.create_now(&mut ReflectedValues(&predicted))?;
        world.set_enabled_now(made, switch, at % 2 == 0)?;
    }
    for _ in 0..2 {
        world.create_now(&mut ReflectedValues(&marks))?;
    }
    Ok(world)
}

/// How many bodies of `world` moved.
fn gauged_moved(world: &mut t3dd_ecs::World) -> Result<usize, EcsError> {
    Ok(values::<Body>(world)?
        .iter()
        .filter(|body| body.x > 0.0)
        .count())
}

#[test]
fn a_query_of_eight_filters_is_walked_with_the_filter_of_the_engine() -> Outcome {
    // On a client: the eight stores of the author and the switch of the engine are walked. A
    // first run sees every row (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.7): the bodies predicted here move once,
    // the others never.
    let mut remote = gauged()?;
    remote.set_authority_check(AuthorityCheck::Remote)?;
    remote.run(&GAUGE)?;
    assert_eq!(gauged_moved(&mut remote)?, 2);
    let moved = |world: &mut t3dd_ecs::World| -> Result<Vec<f32>, EcsError> {
        Ok(values::<Body>(world)?
            .iter()
            .map(|body| body.x)
            .filter(|&x| x > 0.0)
            .collect())
    };
    // The eight marks changed at a step: the eight filters keep the rows by their versions,
    // and the bodies predicted here move, the others never.
    remote.run(&MARK)?;
    remote.run(&GAUGE)?;
    assert_eq!(moved(&mut remote)?, [2.0, 2.0]);
    // Nothing changed since: nothing moves.
    remote.run(&GAUGE)?;
    assert_eq!(moved(&mut remote)?, [2.0, 2.0]);
    // Changed again: once more.
    remote.run(&MARK)?;
    remote.run(&GAUGE)?;
    assert_eq!(moved(&mut remote)?, [3.0, 3.0]);
    // In the resimulation of a track in the scope `marked`, played by the graph of the step: the
    // same.
    let mut runner = Runner::start(0)?;
    let gauge = [&GAUGE];
    let resim = Shape {
        resim: true,
        ..Shape::of(&gauge)
    };
    let mut marked = gauged()?;
    marked.run(&MARK)?;
    let mut machine = Machine::with_shape(&mut runner, marked.into_world(), resim)?;
    machine.play(1)?;
    assert_eq!(gauged_moved(machine.world()?)?, 2);
    machine.release()?;
    // At home, every body whose marks changed.
    let mut here = gauged()?;
    here.run(&MARK)?;
    here.run(&GAUGE)?;
    assert_eq!(gauged_moved(&mut here)?, 6);
    Ok(())
}
