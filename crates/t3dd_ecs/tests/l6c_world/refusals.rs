//! New keys refused, and what was built for the old keys refused after them: a refusal leaves
//! the world as it was, whatever the check that refuses.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::deferred::SystemId;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::stage::RekeyRefusal;
use t3dd_ecs::{
    BatchOrigin, ComponentKey, CreationBatch, EcsError, GraphSlot, GraphSystems, Query,
    SystemSetup, World, codes, system,
};
use t3dd_tasks::{NodeKind, NodeRank};

use crate::support::{
    Anchor, FIRST, FIRST_DENSE, FIRST_LONE, FIRST_RESOURCES, FIRST_RESOURCES_WIDE,
    FIRST_UNRECORDED, FIRST_WIDE, IN_ORDER, Modules, Outcome, REVERSED, SECOND, SECOND_DARK,
    SECOND_RESOURCES, SECOND_RESOURCES_SILENT, Seen, Sight, Speed, key, log_after, next_boundary,
    peopled, sight, types, world,
};

/// Moves every speed on: a parallel system of the trial.
#[system(module = "first", always)]
fn nudge(mut speeds: Query<'_, &mut Speed>) -> Result<(), EcsError> {
    speeds.for_each(|mut speed| speed.x += 1.0)?;
    Ok(())
}

/// Reads the world alone: an exclusive system of the trial.
#[system(module = "first", exclusive)]
fn survey(world: &mut World) -> Result<(), EcsError> {
    world.status().map(drop)
}

/// What a refused rekey leaves: the world as the tests see it, the freeze of its types, the key
/// of each type by its stable name, and its structure log.
#[derive(PartialEq, Debug)]
struct Whole {
    sight: Sight,
    stamp: u64,
    keys: Vec<(&'static str, ComponentKey)>,
    log: (Vec<Seen>, bool),
}

/// What `world` is, whole, its log read after `since`.
fn whole(world: &World, since: WorldVersion) -> Result<Whole, EcsError> {
    let types = world.types();
    Ok(Whole {
        sight: sight(world)?,
        stamp: types.stamp(),
        keys: types.keys().map(|key| (types.name_of(key), key)).collect(),
        log: log_after(world, since)?,
    })
}

/// The refusal of a rekey for the type `ty`, for `reason`.
fn refused(ty: &'static str, reason: RekeyRefusal) -> EcsError {
    EcsError::RekeyRefused {
        ty: Some(ty),
        reason,
    }
}

#[test]
fn rekey_refused_leaves_world_unchanged() -> Outcome {
    let (mut world, made) = peopled(512)?;
    let since = next_boundary(&mut world)?;
    let one = *made.first().ok_or("an entity")?;
    world.insert_now(one, Anchor(77))?;
    let before = whole(&world, since)?;
    // Each check refuses at its own place: a shape, a declaration, a resource held and gone,
    // an event held and gone.
    let refusals = [
        (
            Modules {
                components: &[&FIRST_WIDE, &SECOND],
                resources: IN_ORDER.resources,
            },
            refused("first.speed", RekeyRefusal::LayoutChanged),
        ),
        (
            Modules {
                components: &[&SECOND, &FIRST_UNRECORDED],
                resources: REVERSED.resources,
            },
            refused("first.anchor", RekeyRefusal::DeclarationChanged),
        ),
        (
            Modules {
                components: &[&FIRST_DENSE, &SECOND],
                resources: IN_ORDER.resources,
            },
            refused("first.heat", RekeyRefusal::TypeGone),
        ),
        (
            Modules {
                components: IN_ORDER.components,
                resources: &[&SECOND_RESOURCES],
            },
            refused("first.score", RekeyRefusal::TypeGone),
        ),
        (
            Modules {
                components: REVERSED.components,
                resources: &[&SECOND_RESOURCES_SILENT, &FIRST_RESOURCES],
            },
            refused("second.pong", RekeyRefusal::TypeGone),
        ),
    ];
    for (modules, refusal) in refusals {
        assert_eq!(world.rekey(&types(&modules)?).err(), Some(refusal));
        assert_eq!(whole(&world, since)?, before, "{refusal}");
    }
    // A dense type gone while an archetype holds it.
    let without_second = Modules {
        components: &[&FIRST],
        resources: IN_ORDER.resources,
    };
    let gone = world.rekey(&types(&without_second)?).err();
    assert!(
        matches!(
            gone,
            Some(EcsError::RekeyRefused {
                ty: Some(ty),
                reason: RekeyRefusal::TypeGone,
            }) if ty.starts_with("second.")
        ),
        "{gone:?}"
    );
    assert_eq!(whole(&world, since)?, before);
    // Refused so many times, the world still takes new keys, whole.
    world.rekey(&types(&REVERSED)?)?;
    assert_eq!(whole(&world, since)?.sight, before.sight);
    Ok(())
}

#[test]
fn rekey_refused_while_shares_live() -> Outcome {
    let mut world = world()?;
    let reversed = types(&REVERSED)?;
    let since = next_boundary(&mut world)?;
    let before = whole(&world, since)?;
    // A binding open, then a share it gave that outlives it.
    let mut binding = world.storage_binding()?;
    assert_eq!(world.rekey(&reversed).err(), Some(EcsError::BindingOpen));
    let share = binding.share();
    drop(binding);
    assert_eq!(
        world.rekey(&reversed).err(),
        Some(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::SharesAlive { shares: 1 },
        })
    );
    assert_eq!(whole(&world, since)?, before);
    // The share let go: taken.
    drop(share);
    world.rekey(&reversed)?;
    assert_eq!(world.types().stamp(), reversed.stamp());
    Ok(())
}

#[test]
fn rekey_refused_in_a_step_or_while_changes_wait() -> Outcome {
    let mut world = world()?;
    let held = world.create_now(&mut crate::support::member(0))?;
    let reversed = types(&REVERSED)?;
    let since = next_boundary(&mut world)?;
    // A deferred change that waits for its application.
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(held, Anchor(3));
    })?;
    let before = whole(&world, since)?;
    assert_eq!(
        world.rekey(&reversed).err(),
        Some(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::DeferredPending,
        })
    );
    assert_eq!(whole(&world, since)?, before);
    world.write_queued_now()?;
    // A step open.
    let step = t3dd_ecs::change::VersionRange {
        start: WorldVersion(world.version().0 + 1),
        end: WorldVersion(world.version().0 + 2),
    };
    world.open_step(step)?;
    assert_eq!(world.rekey(&reversed).err(), Some(EcsError::StepOpen));
    world.abandon_step();
    world.rekey(&reversed)?;
    Ok(())
}

#[test]
fn rekey_layout_change_refused() -> Outcome {
    let (mut world, _) = peopled(64)?;
    let since = next_boundary(&mut world)?;
    let before = whole(&world, since)?;
    // A component, then a resource, of the same stable name and another shape: their rows and
    // their values cannot keep their places; the migration of the scene carries them.
    for (modules, ty) in [
        (
            Modules {
                components: &[&FIRST_WIDE, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.speed",
        ),
        (
            Modules {
                components: IN_ORDER.components,
                resources: &[&FIRST_RESOURCES_WIDE, &SECOND_RESOURCES],
            },
            "first.score",
        ),
    ] {
        assert_eq!(
            world.rekey(&types(&modules)?).err(),
            Some(refused(ty, RekeyRefusal::LayoutChanged))
        );
        assert_eq!(whole(&world, since)?, before);
    }
    Ok(())
}

#[test]
fn rekey_declaration_change_refused() -> Outcome {
    let (mut world, _) = peopled(64)?;
    let since = next_boundary(&mut world)?;
    let before = whole(&world, since)?;
    // The record of the replacements, the companion, the switch off at birth: each declared
    // otherwise is refused, with its type.
    for (modules, ty) in [
        (
            Modules {
                components: &[&FIRST_UNRECORDED, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.anchor",
        ),
        (
            Modules {
                components: &[&FIRST_LONE, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.spot",
        ),
        (
            Modules {
                components: &[&FIRST, &SECOND_DARK],
                resources: IN_ORDER.resources,
            },
            "second.lamp",
        ),
    ] {
        assert_eq!(
            world.rekey(&types(&modules)?).err(),
            Some(refused(ty, RekeyRefusal::DeclarationChanged))
        );
        assert_eq!(whole(&world, since)?, before);
    }
    Ok(())
}

#[test]
fn old_types_refused_after_rekey() -> Outcome {
    let mut world = world()?;
    world.create_now(&mut crate::support::member(0))?;
    let old = world.types().clone();
    let speed = key::<Speed>(&world)?;
    // What a host built for the types before: systems and their graph, a query, a batch.
    let nudge = NUDGE.build_for(&SystemSetup::new(world.id(), &old, NodeRank(1)))?;
    let survey = SURVEY.build_for(&SystemSetup::new(world.id(), &old, NodeRank(2)))?;
    let mut systems = GraphSystems::new(world.id(), &old);
    systems.add(NodeRank(1), &NUDGE, &nudge)?;
    let mut query = QueryState::<&Speed>::new(&old)?;
    let mut batch = CreationBatch::new(&old);
    let section = batch.section(&[speed])?;
    batch
        .column(section, speed)?
        .push_reflected(&Speed { x: 2.0 })?;
    batch.group(&[(section, 0, 1)])?;
    world.rekey(&types(&REVERSED)?)?;
    // Each refused where it meets the world: the preparation, the query, the binding of each
    // node, the batch.
    assert_eq!(
        world.prepare_systems(GraphSlot(0), &systems).err(),
        Some(EcsError::TypesChanged)
    );
    assert_eq!(
        world.query(&mut query, WorldVersion(0)).err(),
        Some(EcsError::TypesChanged)
    );
    let mut binding = world.storage_binding()?;
    for built in [nudge, survey] {
        let bound = match built.into_node_spec().kind {
            NodeKind::Parallel(mut task) => task.bind(&mut binding),
            NodeKind::Exclusive(mut task) => task.bind(&mut binding),
            NodeKind::Milestone => Ok(()),
        };
        assert_eq!(
            bound.err().map(|refused| refused.code),
            Some(codes::TYPES_CHANGED)
        );
    }
    // A refused node took no share.
    assert_eq!(world.status()?.storage_shares, 0);
    drop(binding);
    assert_eq!(
        world
            .apply_creation_batch(&mut batch, BatchOrigin::World)
            .err(),
        Some(EcsError::WrongType)
    );
    // Built again from the types of the world: prepared, bound, run.
    let new = world.types().clone();
    let nudge = NUDGE.build_for(&SystemSetup::new(world.id(), &new, NodeRank(1)))?;
    let mut systems = GraphSystems::new(world.id(), &new);
    systems.add(NodeRank(1), &NUDGE, &nudge)?;
    world.prepare_systems(GraphSlot(0), &systems)?;
    let mut binding = world.storage_binding()?;
    if let NodeKind::Parallel(mut task) = nudge.into_node_spec().kind {
        task.bind(&mut binding)
            .map_err(|refused| format!("not bound: {}", refused.code))?;
    }
    drop(binding);
    let mut query = QueryState::<&Speed>::new(&new)?;
    let mut rows = 0;
    world
        .query(&mut query, WorldVersion(0))?
        .for_each(|_| rows += 1)?;
    assert_eq!(rows, 1);
    world.run_system_alone(&NUDGE)?;
    Ok(())
}
