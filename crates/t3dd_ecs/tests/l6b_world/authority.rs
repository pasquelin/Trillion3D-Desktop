//! The systems of the authority beyond the writes of a query (docs/design/ecs.md amendment 24
//! point 26, DEC-136): a system that is not predicted and records changes of structure without
//! saying what it touches, or touching a replicated type, and an exclusive system that is not
//! predicted, run only where the authority is. And the rules of the classes over the resources
//! of a graph, checked before a world is prepared for it (point 27).

use t3dd_ecs::{AuthorityCheck, EcsError, GraphSlot, GraphSystems, SystemSetup};
use t3dd_tasks::NodeRank;

use crate::support::{
    BREED, BREED_SAID, Glow, HERD, HOLD, Health, LEAN, LISTEN, Outcome, PACE, SCATTER, SPARKLE,
    SWAY, duel, values,
};

/// What `system` did in a world of the authority `mode`: the blocks of its run, the healths and
/// the glows the world then holds.
fn ran_in(
    mode: AuthorityCheck,
    system: &'static t3dd_ecs::SystemDecl,
) -> Result<(u32, usize, usize), Box<dyn std::error::Error>> {
    let mut world = duel()?;
    world.set_authority_check(mode);
    let blocks = world.run_alone_at(system, NodeRank(0))?.blocks;
    world.write_queued_now()?;
    let healths = values::<Health>(&mut world)?.len();
    let glows = values::<Glow>(&mut world)?.len();
    Ok((blocks, healths, glows))
}

#[test]
fn remote_world_creates_no_replicated_entity() -> Outcome {
    // Without saying what it touches, or saying a replicated type: it runs where the
    // authority is, and never where it is elsewhere, which would make doubles.
    for system in [&BREED, &BREED_SAID] {
        assert_eq!(ran_in(AuthorityCheck::Off, system)?, (1, 1, 0));
        assert_eq!(ran_in(AuthorityCheck::Remote, system)?, (0, 0, 0));
    }
    // Saying it touches a local type only: it runs everywhere.
    assert_eq!(ran_in(AuthorityCheck::Remote, &SPARKLE)?, (1, 0, 1));
    // Saying it touches no type at all (`touches()`): it runs everywhere too.
    assert_eq!(ran_in(AuthorityCheck::Remote, &HOLD)?, (1, 0, 0));
    let world = duel()?;
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    assert!(BREED.build_for(&setup)?.authority_only);
    assert!(BREED_SAID.build_for(&setup)?.authority_only);
    assert!(!SPARKLE.build_for(&setup)?.authority_only);
    let hold = HOLD.build_for(&setup)?;
    assert!(!hold.authority_only);
    assert_eq!(hold.accesses.touches(), Some(&[][..]));
    // A system that only sends events changes no structure: it is not of the authority.
    assert!(!SWAY.build_for(&setup)?.authority_only);
    Ok(())
}

#[test]
fn remote_world_runs_no_exclusive_system_unless_predicted() -> Outcome {
    assert_eq!(ran_in(AuthorityCheck::Off, &HERD)?.0, 1);
    assert_eq!(ran_in(AuthorityCheck::Remote, &HERD)?.0, 0);
    // An exclusive system `predicted` runs everywhere.
    assert_eq!(ran_in(AuthorityCheck::Remote, &PACE)?.0, 1);
    let world = duel()?;
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    let herd = HERD.build_for(&setup.with_authority(AuthorityCheck::Remote))?;
    assert!(herd.authority_only && herd.left_out());
    let pace = PACE.build_for(&setup.with_authority(AuthorityCheck::Remote))?;
    assert!(!pace.authority_only && !pace.left_out());
    Ok(())
}

#[test]
fn the_classes_cover_the_resources() -> Outcome {
    let mut world = duel()?;
    // A system `cosmetic` writes no resource `predicted`: refused when it is built.
    assert_eq!(
        world.run(&SCATTER).err(),
        Some(EcsError::CosmeticWrite {
            system: "duel.scatter",
            ty: "duel.cursor",
        })
    );
    // A system `predicted` reads no resource a system `cosmetic` of its graph writes.
    let types = world.types().clone();
    let setup = |rank| SystemSetup::new(world.id(), &types, NodeRank(rank));
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(
        NodeRank(1),
        &crate::support::GUST,
        &crate::support::GUST.build_for(&setup(1))?,
    )?;
    systems.check()?;
    systems.add(NodeRank(2), &LEAN, &LEAN.build_for(&setup(2))?)?;
    assert_eq!(
        systems.check().err(),
        Some(EcsError::CosmeticReadByPredicted {
            system: "duel.lean",
            ty: "duel.wind",
        })
    );
    Ok(())
}

#[test]
fn a_graph_refused_by_its_classes_is_never_prepared() -> Outcome {
    let mut world = duel()?;
    let types = world.types().clone();
    let setup = |rank| SystemSetup::new(world.id(), &types, NodeRank(rank));
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(1), &SWAY, &SWAY.build_for(&setup(1))?)?;
    systems.add(NodeRank(2), &LISTEN, &LISTEN.build_for(&setup(2))?)?;
    // Not checked by its compiler: the world checks it, and changes nothing.
    assert_eq!(
        world.prepare_systems(GraphSlot(0), &systems).err(),
        Some(EcsError::CosmeticReadByPredicted {
            system: "duel.listen",
            ty: "duel.footstep",
        })
    );
    let empty = GraphSystems::new(world.id(), &types);
    world.prepare_systems(GraphSlot(0), &empty)?;
    Ok(())
}
