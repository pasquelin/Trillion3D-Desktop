//! What the first round of the full review of ecs-L10a found the going back did not give back
//! exactly, each case a test that fails without its correction: the records of an entity that
//! dies in the same application, the last type `predicted` taken off, a marker without a column,
//! the switches of the rows, the switch `Predicted` of an entity brought back, a birth undone
//! alone, a reload of the types while the window is open, a removal of a type without a
//! starting value, the rules of the scope `all` on the systems, the sink of a host, and a photo
//! declared for another type.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use t3dd_base::TickIndex;
use t3dd_base::test_support::Outcome;
use t3dd_ecs::rollback::{RollbackScope, RollbackScopeRefusal, check_rollback_all_scope};
use t3dd_ecs::spatial::Placement;
use t3dd_ecs::{
    Component, ComponentDecl, ComponentSet, DeferredWriter, EcsError, Predicted, ReflectedValues,
    ResourceWrite, SystemSetup, TypeRegistry, World, system,
};
use t3dd_tasks::NodeRank;

use crate::support::{
    FamilyCursor, Flag, Raw, Speed, Tag, Tied, deferred_writer, open_window, read, rewind_world,
    step,
};

/// The key of `T` in `world`.
fn key_of<T: Component>(world: &World) -> Result<t3dd_ecs::ComponentKey, EcsError> {
    world.types().key_of::<T>().ok_or(EcsError::UnknownType)
}

#[test]
fn an_addition_then_a_destruction_in_one_application_both_undone() -> Outcome {
    let mut world = rewind_world()?;
    let writer = deferred_writer(&mut world)?;
    let entity = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.insert(entity, Tag(7));
            deferred.destroy(entity);
        })
    })?;
    world.rollback_to(TickIndex(0))?;
    // Back as it was: without the type added in the step that destroyed it.
    assert!(world.contains(entity));
    assert_eq!(read::<Tag>(&world, entity)?, None);
    assert_eq!(read::<Speed>(&world, entity)?, Some(Speed(1)));
    Ok(())
}

#[test]
fn a_removal_then_a_destruction_in_one_application_both_undone() -> Outcome {
    let mut world = rewind_world()?;
    let writer = deferred_writer(&mut world)?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Speed::DECL, &Speed(1)),
        (Tag::DECL, &Tag(3)),
    ]))?;
    let tag = key_of::<Tag>(&world)?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.remove(entity, tag);
            deferred.destroy(entity);
        })
    })?;
    world.rollback_to(TickIndex(0))?;
    assert_eq!(read::<Tag>(&world, entity)?, Some(Tag(3)));
    Ok(())
}

#[test]
fn the_last_predicted_type_taken_off_comes_back() -> Outcome {
    let mut world = rewind_world()?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Speed::DECL, &Speed(4)),
        (Tag::DECL, &Tag(1)),
    ]))?;
    let speed = key_of::<Speed>(&world)?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| world.remove_now(entity, speed))?;
    world.rollback_to(TickIndex(0))?;
    assert_eq!(read::<Speed>(&world, entity)?, Some(Speed(4)));
    Ok(())
}

#[test]
fn a_marker_without_a_column_comes_back() -> Outcome {
    let mut world = rewind_world()?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Speed::DECL, &Speed(4)),
        (Flag::DECL, &Flag),
    ]))?;
    let flag = key_of::<Flag>(&world)?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| world.remove_now(entity, flag))?;
    world.rollback_to(TickIndex(0))?;
    assert!(world.has(entity, flag)?);
    Ok(())
}

#[test]
fn the_switch_of_a_row_comes_back() -> Outcome {
    let mut world = rewind_world()?;
    let placement = key_of::<Placement>(&world)?;
    let turned = world.create_now(&mut ReflectedValues(&[(
        Placement::DECL,
        &Placement::default(),
    )]))?;
    let doomed = world.create_now(&mut ReflectedValues(&[(
        Placement::DECL,
        &Placement::default(),
    )]))?;
    // The switch of `Placement` is off at birth: on for the one destroyed.
    world.set_enabled_now(doomed, placement, true)?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| {
        world.set_enabled_now(turned, placement, true)?;
        world.destroy_now(doomed)
    })?;
    world.rollback_to(TickIndex(0))?;
    // The switch turned in the step undone; the one of the entity brought back, as it was.
    assert!(!world.is_enabled(turned, placement)?);
    assert!(world.is_enabled(doomed, placement)?);
    Ok(())
}

#[test]
fn an_entity_brought_back_stays_predicted() -> Outcome {
    let mut world = rewind_world()?;
    let predicted = key_of::<Predicted>(&world)?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Speed::DECL, &Speed(1)),
        (Predicted::DECL, &Predicted),
    ]))?;
    open_window(&mut world, 8, RollbackScope::Marked)?;
    step(&mut world, 1, |world| world.destroy_now(entity))?;
    world.rollback_to(TickIndex(0))?;
    // Played again: no false turn of its switch is kept, the entity stays followed.
    step(&mut world, 1, |world| world.insert_now(entity, Speed(9)))?;
    world.rollback_to(TickIndex(0))?;
    assert!(world.is_enabled(entity, predicted)?);
    assert_eq!(read::<Speed>(&world, entity)?, Some(Speed(1)));
    Ok(())
}

#[test]
fn a_birth_undone_takes_no_older_entity_with_it() -> Outcome {
    let mut world = rewind_world()?;
    let tied = key_of::<Tied>(&world)?;
    let older = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| {
        let born = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(2))]))?;
        // The older entity is destroyed with the newborn, by its link.
        world.relate_now(tied, older, born, &Tied)
    })?;
    // No going back undoes that link: refused, and nothing lost.
    assert!(matches!(
        world.rollback_to(TickIndex(0)),
        Err(EcsError::RollbackBeforeLoad { .. })
    ));
    assert!(world.contains(older));
    Ok(())
}

#[test]
fn a_reload_of_the_types_waits_for_the_window_to_close() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let mut types = TypeRegistry::new();
    types.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    types.declare(&crate::support::REWIND);
    types.declare(&OTHER);
    types.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    types.declare_resources(&crate::support::REWIND_RESOURCES);
    let frozen = types.freeze()?;
    // Refused from the preparation, before anything is let go for the new keys.
    assert!(matches!(
        world.prepare_rekey(&frozen).map(|_| ()),
        Err(EcsError::RekeyRefused {
            reason: t3dd_ecs::RekeyRefusal::RollbackWindowOpen,
            ..
        })
    ));
    assert!(matches!(
        world.rekey(&frozen),
        Err(EcsError::RekeyRefused {
            reason: t3dd_ecs::RekeyRefusal::RollbackWindowOpen,
            ..
        })
    ));
    Ok(())
}

/// A module of one more type, to give the world new keys.
static OTHER: ComponentSet = ComponentSet {
    module: "other",
    components: &[&ComponentDecl::of::<OtherCount>()],
};

/// The type of `OTHER`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "other.count")]
struct OtherCount(u32);

#[test]
fn a_type_without_a_starting_value_is_removed_and_comes_back() -> Outcome {
    let mut world = rewind_world()?;
    let entity = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    world.insert_now(entity, Raw(5))?;
    let raw = key_of::<Raw>(&world)?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| world.remove_now(entity, raw))?;
    world.rollback_to(TickIndex(0))?;
    assert_eq!(read::<Raw>(&world, entity)?, Some(Raw(5)));
    Ok(())
}

/// Makes entities, predicted, touching no type and destroying none: the scope `all` follows
/// what it makes all the same.
#[system(module = "rewind", predicted, touches(), destroys_with())]
pub fn born_bare(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    let _ = deferred;
    Ok(())
}

/// Writes a resource `predicted` without being predicted.
#[system(module = "rewind")]
pub fn cursor_by_hand(mut cursor: ResourceWrite<'_, FamilyCursor>) -> Result<(), EcsError> {
    cursor.0 += 1;
    Ok(())
}

#[test]
fn the_scope_all_admits_bare_births_and_refuses_resources_written_unpredicted() -> Outcome {
    let world = rewind_world()?;
    let setup = SystemSetup::new(world.id(), world.types(), NodeRank(0));
    let bare = BORN_BARE.build_for(&setup)?;
    assert_eq!(check_rollback_all_scope(world.types(), &[&bare]), Ok(()));
    let writer = CURSOR_BY_HAND.build_for(&setup)?;
    assert!(matches!(
        check_rollback_all_scope(world.types(), &[&writer]),
        Err(RollbackScopeRefusal::UnpredictedWriter { .. })
    ));
    Ok(())
}

/// A sink of a host that counts the rows it receives and frees every index.
struct HostSink(Arc<AtomicU32>);

impl t3dd_ecs::RemovedRowSink for HostSink {
    fn take_row(
        &mut self,
        _entity: t3dd_ecs::EntityHandle,
        _row: &mut dyn t3dd_ecs::DetachedColumn,
        _at: u32,
    ) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    fn on_destroy(&mut self, _entity: t3dd_ecs::EntityHandle) -> t3dd_ecs::deferred::IndexFate {
        t3dd_ecs::deferred::IndexFate::Free
    }
}

#[test]
fn the_window_never_opens_over_a_sink_of_a_host() -> Outcome {
    let mut world = rewind_world()?;
    let speed = key_of::<Speed>(&world)?;
    let taken = Arc::new(AtomicU32::new(0));
    world.set_removed_row_sink(speed, Some(Box::new(HostSink(taken.clone()))))?;
    let refused = open_window(&mut world, 8, RollbackScope::All)
        .err()
        .ok_or("refused")?;
    assert_eq!(
        refused.downcast_ref::<EcsError>(),
        Some(&EcsError::RollbackSinkTaken)
    );
    // The window closed, and the sink of the host still receives the rows, the index freed.
    assert_eq!(world.rollback_window(), 0);
    let entity = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    let index = entity.raw().index();
    world.destroy_now(entity)?;
    assert_eq!(taken.load(Ordering::Relaxed), 1);
    let next = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(2))]))?;
    assert_eq!(next.raw().index(), index);
    Ok(())
}

/// The outcome of one lot of a graph of the nodes of the photo built for `built`, run on a
/// world whose window follows `follows`.
fn photo_run(built: RollbackScope, follows: RollbackScope) -> Outcome<t3dd_tasks::RunOutcome> {
    let mut world = rewind_world()?;
    world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    open_window(&mut world, 8, follows)?;
    let nodes = t3dd_ecs::rollback::capture_nodes(world.id(), world.types(), built);
    let mut runner = crate::runner::Runner::start(1)?;
    let slot = runner.scheduler.reserve_graph_slot()?;
    runner.install_in(
        slot,
        t3dd_tasks::GraphSpec::new("test.photo", nodes.stores),
        &world,
    )?;
    let back = runner.lot(slot, 1, Box::new(world))?;
    Ok(back.outcome)
}

#[test]
fn a_photo_node_refuses_a_scope_it_was_not_built_for() -> Outcome {
    // Built for `all`, run where the world follows `marked`: refused, typed.
    match photo_run(RollbackScope::All, RollbackScope::Marked)? {
        t3dd_tasks::RunOutcome::Failed { code, .. } => {
            assert_eq!(code, t3dd_ecs::codes::ROLLBACK_SCOPE_CHANGED);
        }
        other => return Err(format!("refused, not {other:?}").into()),
    }
    // Built for the scope the world follows: played.
    for scope in [RollbackScope::All, RollbackScope::Marked] {
        assert!(matches!(
            photo_run(scope, scope)?,
            t3dd_tasks::RunOutcome::Done
        ));
    }
    Ok(())
}

#[test]
fn the_state_said_after_a_reload_of_the_types() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 8, RollbackScope::Marked)?;
    open_window(&mut world, 0, RollbackScope::Marked)?;
    world.rekey(&reloaded_types()?)?;
    // The state said at once: the scope kept, the window closed, nothing given back.
    let status = world.rollback_status();
    assert_eq!(status.scope, RollbackScope::Marked);
    assert_eq!(status.window, 0);
    assert_eq!(status.restores, 0);
    Ok(())
}

/// The types of the tests, a module declared first: every key of the world moves.
fn reloaded_types() -> Outcome<t3dd_ecs::FrozenTypes> {
    let mut types = TypeRegistry::new();
    types.declare(&OTHER);
    types.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    types.declare(&crate::support::REWIND);
    types.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    types.declare_resources(&crate::support::REWIND_RESOURCES);
    Ok(types.freeze()?)
}

#[test]
fn no_sink_is_plugged_over_an_open_window() -> Outcome {
    let mut world = rewind_world()?;
    let speed = key_of::<Speed>(&world)?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let taken = Arc::new(AtomicU32::new(0));
    assert_eq!(
        world
            .set_removed_row_sink(speed, Some(Box::new(HostSink(taken))))
            .err(),
        Some(EcsError::RollbackSinkWindowOpen)
    );
    // The graveyard is still the sink: a destroyed entity comes back.
    let entity = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    step(&mut world, 1, |_| Ok(()))?;
    step(&mut world, 2, |world| world.destroy_now(entity))?;
    world.rollback_to(TickIndex(1))?;
    assert!(world.contains(entity));
    Ok(())
}

#[test]
fn switches_come_back_through_the_deferred_path() -> Outcome {
    let mut world = rewind_world()?;
    let writer = deferred_writer(&mut world)?;
    let placement = key_of::<Placement>(&world)?;
    // Three entities of one archetype, the last on; the first two destroyed in one
    // application: the last row moves into the place of the first while the plan runs.
    let mut made = Vec::new();
    for _ in 0..3 {
        made.push(world.create_now(&mut ReflectedValues(&[(
            Placement::DECL,
            &Placement::default(),
        )]))?);
    }
    world.set_enabled_now(made[0], placement, true)?;
    world.set_enabled_now(made[2], placement, true)?;
    let fresh = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| {
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            deferred.destroy(made[0]);
            deferred.destroy(made[1]);
            // A type with a switch given, then the entity destroyed, in the same application.
            deferred.insert(fresh, Placement::default());
            deferred.destroy(fresh);
        })
    })?;
    world.rollback_to(TickIndex(0))?;
    assert!(world.is_enabled(made[0], placement)?);
    assert!(!world.is_enabled(made[1], placement)?);
    assert!(world.is_enabled(made[2], placement)?);
    assert!(world.contains(fresh));
    assert!(!world.has(fresh, placement)?);
    Ok(())
}

#[test]
fn a_switch_removed_comes_back_with_its_component() -> Outcome {
    let mut world = rewind_world()?;
    let placement = key_of::<Placement>(&world)?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Speed::DECL, &Speed(1)),
        (Placement::DECL, &Placement::default()),
    ]))?;
    // Off at its birth, turned on.
    world.set_enabled_now(entity, placement, true)?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| world.remove_now(entity, placement))?;
    world.rollback_to(TickIndex(0))?;
    assert!(world.is_enabled(entity, placement)?);
    Ok(())
}

#[test]
fn the_window_opens_again_after_a_reload_of_the_types() -> Outcome {
    let mut world = rewind_world()?;
    let entity = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    open_window(&mut world, 8, RollbackScope::All)?;
    open_window(&mut world, 0, RollbackScope::All)?;
    // New types, a module declared first: every key of the world moves, `Speed`'s with them.
    let before = key_of::<Speed>(&world)?;
    world.rekey(&reloaded_types()?)?;
    assert_ne!(key_of::<Speed>(&world)?, before);
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| world.insert_now(entity, Speed(9)))?;
    world.rollback_to(TickIndex(0))?;
    assert_eq!(read::<Speed>(&world, entity)?, Some(Speed(1)));
    Ok(())
}

/// The photo of `Speed` declared for a type of another description.
static MISMATCHED: ComponentDecl = ComponentDecl::of::<OtherCount>().predicted::<Speed>();

/// The module of `MISMATCHED`.
static MISMATCHED_SET: ComponentSet = ComponentSet {
    module: "other",
    components: &[&MISMATCHED],
};

#[test]
fn a_photo_of_another_type_is_refused_at_the_freeze() -> Outcome {
    let mut types = TypeRegistry::new();
    types.declare(&MISMATCHED_SET);
    let refused = types.freeze().err().ok_or("refused")?;
    assert_eq!(
        t3dd_base::HasErrorCode::code(&refused),
        t3dd_ecs::codes::DECLARATION_REFUSED
    );
    Ok(())
}
