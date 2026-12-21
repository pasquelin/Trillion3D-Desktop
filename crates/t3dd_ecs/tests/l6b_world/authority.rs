//! The systems of the authority beyond the writes of a query (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md amendment 24
//! point 26, DEC-136): a system that is not predicted and records changes of structure without
//! saying what it touches, or touching a replicated type, and an exclusive system that is not
//! predicted, run only where the authority is. And the rules of the classes over the resources
//! of a graph, checked before a world is prepared for it (point 27).

use t3dd_base::test_support::Outcome;
use t3dd_ecs::{AuthorityCheck, Component, EcsError, GraphSlot, GraphSystems, SystemSetup};
use t3dd_tasks::{GraphSpec, NodeRank};

use crate::runner::{Machine, Runner, Shape, bound_to, compile, compile_shape, refused_by};
use crate::support::{
    BREED, BREED_SAID, GLOW, GUST, Glow, HEAL, HERD, HOLD, Health, LEAN, LISTEN, PACE, SCATTER,
    SPARKLE, SWAY, SWING, create, duel, values,
};

/// What `system` did in a world of the authority `mode`: the blocks of its run, the healths and
/// the glows the world then holds.
fn ran_in(
    mode: AuthorityCheck,
    system: &'static t3dd_ecs::SystemDecl,
) -> Outcome<(u32, usize, usize)> {
    let mut world = duel()?;
    world.set_authority_check(mode)?;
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
        Some(EcsError::CosmeticWritesPredictedResource {
            system: "duel.scatter",
            ty: "duel.cursor",
        })
    );
    // A system `predicted` reads no resource a system `cosmetic` of its graph writes.
    let types = world.types().clone();
    let setup = |rank| SystemSetup::new(world.id(), &types, NodeRank(rank));
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(1), &GUST, &GUST.build_for(&setup(1))?)?;
    systems.check()?;
    systems.add(NodeRank(2), &LEAN, &LEAN.build_for(&setup(2))?)?;
    assert_eq!(
        systems.check().err(),
        Some(EcsError::CosmeticSourceReadByPredicted {
            system: "duel.lean",
            ty: "duel.wind",
        })
    );
    Ok(())
}

#[test]
fn a_graph_refused_by_its_classes_is_never_prepared() -> Outcome {
    // A graph of `SWAY` alone, prepared, bound and played.
    let mut runner = Runner::start(0)?;
    let mut machine = Machine::new(&mut runner, duel()?.into_world(), &[&SWAY])?;
    machine.play(1)?;
    let world = machine.world()?;
    let types = world.types().clone();
    let setup = |rank| SystemSetup::new(world.id(), &types, NodeRank(rank));
    let sway = SWAY.build_for(&setup(1))?;
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(1), &SWAY, &sway)?;
    systems.add(NodeRank(2), &LISTEN, &LISTEN.build_for(&setup(2))?)?;
    // Not checked by its compiler: the world checks it first, and changes nothing.
    assert_eq!(
        world.prepare_systems(GraphSlot(0), &systems).err(),
        Some(EcsError::CosmeticSourceReadByPredicted {
            system: "duel.listen",
            ty: "duel.footstep",
        })
    );
    // No writer was registered for the system of the graph refused: its node is refused at
    // the binding, as for a world never prepared for it.
    let graph = machine
        .runner
        .scheduler
        .compile_graph(GraphSpec::new("test.refused", vec![sway.into_node_spec()]))?;
    let world = machine.world()?;
    let refused = refused_by(world, graph, "bound without a writer")?;
    assert_eq!(refused.error.code, t3dd_ecs::codes::BIND_WRONG_VALUE);
    // The graph prepared before still runs, its writer and its graph untouched.
    machine.play(2)?;
    machine.release()?;
    Ok(())
}

#[test]
fn the_mode_of_authority_is_kept_by_the_graph() -> Outcome {
    // A test world builds its systems again when the mode changes, in both ways.
    let mut world = duel()?;
    create(&mut world, 1, &[(Health::DECL, &Health(1))])?;
    world.run(&HEAL)?;
    assert_eq!(values::<Health>(&mut world)?, [Health(2)]);
    world.set_authority_check(AuthorityCheck::Remote)?;
    assert_eq!(world.run_alone_at(&HEAL, NodeRank(0))?.blocks, 0);
    assert_eq!(values::<Health>(&mut world)?, [Health(2)]);
    assert_eq!(world.left_out().collect::<Vec<_>>(), ["duel.heal"]);
    world.set_authority_check(AuthorityCheck::Off)?;
    world.run(&HEAL)?;
    assert_eq!(values::<Health>(&mut world)?, [Health(3)]);
    assert_eq!(world.left_out().count(), 0);
    // A graph keeps the mode its systems were built for: a world of another mode refuses it,
    // in both ways.
    for (built_for, world_in) in [
        (AuthorityCheck::Off, AuthorityCheck::Remote),
        (AuthorityCheck::Remote, AuthorityCheck::Off),
    ] {
        let mut world = duel()?;
        let types = world.types().clone();
        let systems = [&GLOW, &SWING];
        let compiled = if built_for == AuthorityCheck::Off {
            compile(world.id(), &types, &systems)?
        } else {
            compile_shape(world.id(), &types, built_for, Shape::of(&systems))?
        };
        world.set_authority_check(world_in)?;
        let refused = world.prepare_systems(GraphSlot(0), &compiled.systems).err();
        assert_eq!(
            refused,
            Some(EcsError::AuthorityMismatch {
                graph: built_for,
                world: world_in,
            })
        );
        assert_eq!(
            refused.map(|error| t3dd_base::HasErrorCode::code(&error)),
            Some(t3dd_ecs::codes::BIND_WRONG_VALUE)
        );
        // Of its own mode, it is prepared, and bound.
        world.set_authority_check(built_for)?;
        world.prepare_systems(GraphSlot(0), &compiled.systems)?;
        let runner = Runner::start(0)?;
        drop(bound_to(
            &world,
            runner.scheduler.compile_graph(compiled.spec)?,
        )?);
    }
    // Systems built for two modes are never gathered in one graph.
    let world = duel()?;
    let types = world.types().clone();
    let setup = SystemSetup::new(world.id(), &types, NodeRank(0));
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(0), &GLOW, &GLOW.build_for(&setup)?)?;
    let remote = SWING.build_for(&setup.with_authority(AuthorityCheck::Remote))?;
    assert_eq!(
        systems.add(NodeRank(0), &SWING, &remote).err(),
        Some(EcsError::AuthorityMismatch {
            graph: AuthorityCheck::Off,
            world: AuthorityCheck::Remote,
        })
    );
    Ok(())
}

#[test]
fn a_client_step_leaves_out_the_systems_of_the_authority() -> Outcome {
    // The step of a client: the systems of the authority take no node and are listed, the
    // others run, in their order, at the ranks that follow.
    let mut world = duel()?;
    world.set_authority_check(AuthorityCheck::Remote)?;
    create(
        &mut world,
        2,
        &[(Health::DECL, &Health(1)), (Glow::DECL, &Glow(0.0))],
    )?;
    let types = world.types().clone();
    let systems = [&GLOW, &HEAL, &BREED, &SPARKLE];
    let compiled = compile_shape(
        world.id(),
        &types,
        AuthorityCheck::Remote,
        Shape::of(&systems),
    )?;
    assert_eq!(
        compiled.systems.left_out().collect::<Vec<_>>(),
        ["duel.heal", "duel.breed"]
    );
    let placed: Vec<&str> = compiled
        .spec
        .nodes
        .iter()
        .map(|node| node.name)
        .filter(|name| name.starts_with("duel."))
        .collect();
    assert_eq!(placed, ["duel.glow", "duel.sparkle"]);
    // Played on the scheduler, two steps: no health healed nor bred; the glows of the step
    // before glow, those created by `SPARKLE` after `GLOW` ran come at the end of the step.
    let mut runner = Runner::start(0)?;
    let mut machine = Machine::with_shape(&mut runner, world.into_world(), Shape::of(&systems))?;
    machine.play(2)?;
    let world = machine.world()?;
    assert_eq!(values::<Health>(world)?, [Health(1); 2]);
    let mut glows: Vec<f32> = values::<Glow>(world)?.iter().map(|glow| glow.0).collect();
    glows.sort_by(f32::total_cmp);
    assert_eq!(glows, [0.0, 1.0, 2.0, 2.0]);
    machine.release()?;
    Ok(())
}

#[test]
fn a_graph_bound_in_one_mode_is_refused_in_the_other() -> Outcome {
    // A graph prepared in one mode, the mode of the world changed before its binding: refused
    // at the binding, in both ways, for a parallel system and for an exclusive one; prepared
    // again for the new mode, it binds and runs.
    let ordinary = [&GLOW];
    let exclusive = [&PACE];
    for (built_for, then) in [
        (AuthorityCheck::Off, AuthorityCheck::Remote),
        (AuthorityCheck::Remote, AuthorityCheck::Off),
    ] {
        for systems in [&ordinary[..], &exclusive[..]] {
            let mut world = duel()?;
            world.set_authority_check(built_for)?;
            let types = world.types().clone();
            let compiled = compile_shape(world.id(), &types, built_for, Shape::of(systems))?;
            world.prepare_systems(GraphSlot(0), &compiled.systems)?;
            world.set_authority_check(then)?;
            let runner = Runner::start(0)?;
            let graph = runner.scheduler.compile_graph(compiled.spec)?;
            let refused = refused_by(&world, graph, "bound in another mode")?;
            assert_eq!(refused.error.code, t3dd_ecs::codes::BIND_WRONG_VALUE);
            drop(runner);
            // Built and prepared again for the mode of the world: it binds, and runs.
            let mut runner = Runner::start(0)?;
            let mut machine =
                Machine::with_shape(&mut runner, world.into_world(), Shape::of(systems))?;
            machine.play(1)?;
            machine.release()?;
        }
    }
    Ok(())
}

#[test]
fn an_exclusive_system_refuses_the_binding_of_another_world() -> Outcome {
    // The node of an exclusive system alone, compiled for one world, bound to another of the
    // same mode: refused at the binding, as the other nodes refuse it.
    let world = duel()?;
    let other = duel()?;
    let types = world.types().clone();
    let pace = PACE.build_for(&SystemSetup::new(world.id(), &types, NodeRank(0)))?;
    let runner = Runner::start(0)?;
    let graph = runner.scheduler.compile_graph(GraphSpec::new(
        "test.exclusive",
        vec![pace.into_node_spec()],
    ))?;
    let refused = refused_by(&other, graph, "bound to another world")?;
    assert_eq!(refused.error.code, t3dd_ecs::codes::BIND_WRONG_VALUE);
    Ok(())
}
