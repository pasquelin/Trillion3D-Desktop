//! What a system `predicted` sees and writes where the entities are predicted (docs/design/
//! ecs.md §3.17.1, amendment 24 points 34 and 35 (d)): in a resimulation in the scope `marked`
//! and in a world whose authority is elsewhere, its queries that write keep the entities
//! predicted there, those that only read see the whole world; and the filter of the engine
//! takes no place of the author's.

use t3dd_ecs::{
    AuthorityCheck, Component, EcsError, Predicted, ReflectedValues, SystemSetup, TestWorld,
};
use t3dd_tasks::NodeRank;

use crate::runner::{Machine, Runner, Shape};
use crate::support::{
    BUMP, Body, GAUGE, Health, Idle, OVERGAUGE, Outcome, Probe, Wall, duel, values,
};

/// A world of four bodies predicted here, two whose switch `Predicted` is off (marked
/// `Idle`), three players received with their health and without `Predicted`, and three walls
/// of the scenery.
fn scene() -> Result<TestWorld, Box<dyn std::error::Error>> {
    let mut world = duel()?;
    let switch = world
        .types()
        .key_of::<Predicted>()
        .ok_or(EcsError::UnknownType)?;
    let body = Body { x: 0.0 };
    for _ in 0..4 {
        world.create_now(&mut ReflectedValues(&[
            (Body::DECL, &body),
            (Predicted::DECL, &Predicted),
        ]))?;
    }
    for _ in 0..2 {
        let idle = world.create_now(&mut ReflectedValues(&[
            (Body::DECL, &body),
            (Predicted::DECL, &Predicted),
            (Idle::DECL, &Idle(0)),
        ]))?;
        world.set_enabled_now(idle, switch, false)?;
    }
    for _ in 0..3 {
        world.create_now(&mut ReflectedValues(&[
            (Body::DECL, &body),
            (Health::DECL, &Health(1)),
        ]))?;
    }
    for _ in 0..3 {
        world.create_now(&mut ReflectedValues(&[(Wall::DECL, &Wall { x: 0.0 })]))?;
    }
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
    remote.set_authority_check(AuthorityCheck::Remote);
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
