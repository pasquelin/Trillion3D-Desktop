//! The families of systems of a cadence and a budget (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9): the gate of
//! a parameter read by the plan before any version, which plans no block when it is shut; an
//! exclusive system refused in a family; the rows a quota serves in the order of the walk,
//! the same whatever the size of the chunks. The quota is a double of `StepQuota`, which is
//! `t3dd_frame`'s, above this crate.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{Component, EcsError, GraphSystems, ReflectedValues, SystemSetup};
use t3dd_tasks::NodeRank;

use crate::machine;
use crate::support::{
    Body, BornIn, Cadence, SERVE, SWING, Served, TALLY, TIDY, create, duel, duel_with, set_cadence,
    values,
};

/// How many rows of `world` a family served.
fn served(world: &mut t3dd_ecs::World) -> Result<usize, EcsError> {
    Ok(values::<Served>(world)?.iter().filter(|s| s.0 > 0).count())
}

#[test]
fn family_gate_plans_zero() -> Outcome {
    let mut world = duel()?;
    // Three chunks of rows (chunks of one page: 1 024 rows of `Served`).
    create(&mut world, 3 * 1024, &[(Served::DECL, &Served(0))])?;
    let shut = |due, quota, passes| Cadence { due, quota, passes };
    // Off the cadence, a quota of zero, a pass the step does not make: no block, though the
    // rows it walks have just been made and the member that is not `always` never ran — its
    // first plan would be due: the gate wins over a first plan that would be due.
    for cadence in [shut(false, 100, 1), shut(true, 0, 1), shut(true, 100, 0)] {
        set_cadence(&mut world, cadence)?;
        let report = world.run_alone_at(&SERVE, NodeRank(0))?;
        assert_eq!(report.blocks, 0, "{cadence:?}");
        let report = world.run_alone_at(&TALLY, NodeRank(1))?;
        assert_eq!(report.blocks, 0, "{cadence:?}");
        assert_eq!(served(&mut world)?, 0);
    }
    // Open: the member `always` runs as one task (it writes the cursor) and serves its quota;
    // the other walks its three chunks, at its first run.
    set_cadence(&mut world, shut(true, 100, 1))?;
    assert_eq!(world.run_alone_at(&TALLY, NodeRank(1))?.blocks, 3);
    assert_eq!(world.run_alone_at(&SERVE, NodeRank(0))?.blocks, 1);
    world.write_queued_now()?;
    assert_eq!(served(&mut world)?, 100);
    // Open, the rows it reads changed since its run: its three chunks again; unchanged since:
    // nothing.
    assert_eq!(world.run_alone_at(&TALLY, NodeRank(1))?.blocks, 3);
    assert_eq!(world.run_alone_at(&TALLY, NodeRank(1))?.blocks, 0);
    // A system without a gate is not touched by it.
    create(&mut world, 1, &[(Body::DECL, &Body { x: 0.0 })])?;
    set_cadence(&mut world, shut(false, 0, 0))?;
    assert_eq!(world.run_alone_at(&SWING, NodeRank(2))?.blocks, 1);
    Ok(())
}

#[test]
fn family_on_exclusive_refused() -> Outcome {
    // The derivation refuses `exclusive` with `family` on the key; a declaration written by
    // hand is refused when it is built.
    let mut world = duel()?;
    assert_eq!(
        world.run(&TIDY).err(),
        Some(EcsError::FamilyOnExclusive {
            system: "duel.tidy",
        })
    );
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    assert_eq!(
        TIDY.build_for(&setup).err(),
        Some(EcsError::FamilyOnExclusive {
            system: "duel.tidy",
        })
    );
    // A parallel system of a family is admitted, and so is its graph.
    let serve = SERVE.build_for(&setup)?;
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(0), &SERVE, &serve)?;
    systems.check()?;
    Ok(())
}

/// The entities a family served, step by step, in the order of the walk, in a world of chunks
/// of `chunk_bytes`: each entity named by its rank of creation (`BornIn`), with the step it was
/// served at. `rows` rows made, every `gap`-th destroyed and as many made again after them, so
/// that the order of the walk is not the order of creation; then `steps` steps, one in `every`
/// due, `quota` rows each time.
fn served_with(
    chunk_bytes: u32,
    rows: u32,
    gap: usize,
    steps: u32,
    every: u32,
    quota: u32,
) -> Result<Vec<(u32, u32)>, EcsError> {
    let mut world = duel_with(&machine::rules_with_chunk(chunk_bytes, 1))?;
    let mut born = 0_u32;
    let mut make = |world: &mut t3dd_ecs::World| {
        let made = world.create_now(&mut ReflectedValues(&[
            (Served::DECL, &Served(0)),
            (BornIn::DECL, &BornIn(born)),
        ]));
        born += 1;
        made
    };
    let made = (0..rows)
        .map(|_| make(&mut world))
        .collect::<Result<Vec<_>, _>>()?;
    let gone: Vec<_> = made.iter().step_by(gap).copied().collect();
    for &entity in &gone {
        world.destroy_now(entity)?;
    }
    for _ in &gone {
        make(&mut world)?;
    }
    for step in 0..steps {
        set_cadence(
            &mut world,
            Cadence {
                due: step % every == 0,
                quota,
                passes: 1,
            },
        )?;
        world.run(&SERVE)?;
    }
    let mut both = QueryState::<(&BornIn, &Served)>::new(world.types())?;
    let mut found = Vec::new();
    world
        .query(&mut both, WorldVersion(0))?
        .for_each(|(born, served)| found.push((born.0, served.0)))?;
    Ok(found)
}

#[test]
fn family_rows_same_any_chunk_size() -> Outcome {
    // 3 000 rows, a quota of 700 at each due step, one step in two: small chunks of a few
    // hundred rows cut the quotas at their bounds, large ones hold every row. The fifth service
    // reaches the end and serves what is left; the sixth starts again at the first row.
    let small = served_with(1024, 3000, 31, 12, 2, 700)?;
    let large = served_with(64 * 1024, 3000, 31, 12, 2, 700)?;
    // The same entities, in the same order, each served at the same step.
    assert_eq!(small, large);
    let expected: Vec<u32> = (0..3000_u32)
        .map(|rank| if rank < 700 { 6 } else { rank / 700 + 1 })
        .collect();
    let steps: Vec<u32> = small.iter().map(|&(_, served)| served).collect();
    assert_eq!(steps, expected);
    // The walk is not the order of creation: the entities made again took the places left.
    let order: Vec<u32> = small.iter().map(|&(born, _)| born).collect();
    assert!(!order.is_sorted(), "{order:?}");
    Ok(())
}
