//! The families of systems of a cadence and a budget (docs/design/ecs.md §3.9): the gate of
//! a parameter read by the plan before any version, which plans no block when it is shut; an
//! exclusive system refused in a family; the rows a quota serves in the order of the walk,
//! the same whatever the size of the chunks. The quota is a double of `StepQuota`, which is
//! `t3dd_frame`'s, above this crate.

use t3dd_ecs::{Component, EcsError, GraphSystems, SystemSetup};
use t3dd_tasks::NodeRank;

use crate::machine;
use crate::support::{
    Body, Cadence, Outcome, SERVE, SWING, Served, TIDY, create, duel, duel_with, set_cadence,
    values,
};

#[test]
fn family_gate_plans_zero() -> Outcome {
    let mut world = duel()?;
    create(&mut world, 512, &[(Served::DECL, &Served(0))])?;
    let shut = |due, quota, passes| Cadence { due, quota, passes };
    // Off the cadence, a quota of zero, a pass the step does not make: no block, though the
    // rows it walks have just been made (the versions are never read).
    for cadence in [shut(false, 100, 1), shut(true, 0, 1), shut(true, 100, 0)] {
        set_cadence(&mut world, cadence)?;
        let report = world.run_alone_at(&SERVE, NodeRank(0))?;
        assert_eq!(report.blocks, 0, "{cadence:?}");
        assert_eq!(
            values::<Served>(&mut world)?
                .iter()
                .filter(|s| s.0 > 0)
                .count(),
            0
        );
    }
    // Open: it runs, and serves its quota.
    set_cadence(&mut world, shut(true, 100, 1))?;
    assert!(world.run_alone_at(&SERVE, NodeRank(0))?.blocks > 0);
    let served = values::<Served>(&mut world)?;
    assert_eq!(served.iter().filter(|s| s.0 > 0).count(), 100);
    // A system without a gate is not touched by it.
    create(&mut world, 1, &[(Body::DECL, &Body { x: 0.0 })])?;
    set_cadence(&mut world, shut(false, 0, 0))?;
    assert!(world.run_alone_at(&SWING, NodeRank(1))?.blocks > 0);
    Ok(())
}

#[test]
fn family_on_exclusive_refused() -> Outcome {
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

/// The rows a family served, step by step, in a world of `rows` rows of chunks of
/// `chunk_bytes`: one step in `every`, `quota` rows each time.
fn served_with(
    chunk_bytes: u32,
    rows: u32,
    steps: u32,
    every: u32,
    quota: u32,
) -> Result<Vec<u32>, EcsError> {
    let mut world = duel_with(&machine::rules_with_chunk(chunk_bytes, 1))?;
    create(&mut world, rows, &[(Served::DECL, &Served(0))])?;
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
    Ok(values::<Served>(&mut world)?.iter().map(|s| s.0).collect())
}

#[test]
fn family_rows_same_any_chunk_size() -> Outcome {
    // A family of one step in four, a quota of 100, over 10⁴ rows: twelve steps serve three
    // times, the rows 0 to 299, in the order of the walk.
    let small = served_with(1024, 10_000, 12, 4, 100)?;
    let large = served_with(64 * 1024, 10_000, 12, 4, 100)?;
    assert_eq!(small, large);
    let expected: Vec<u32> = (0..10_000_u32)
        .map(|rank| if rank < 300 { rank / 100 + 1 } else { 0 })
        .collect();
    assert_eq!(small, expected);
    Ok(())
}
