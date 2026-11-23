//! The handles of the entities, their reservation in advance, and the immediate changes.

use t3dd_ecs::{EcsError, EntityHandle, ReflectedValues, World};
use t3dd_reflect::value_as;

use crate::support::{
    Frozen, Mood, Nothing, One, Outcome, Position, Two, Velocity, at, position_of, rules,
    test_types, test_world,
};

#[test]
fn handle_stale_after_destroy_never_the_next_entity() -> Outcome {
    let mut world = test_world()?;
    let first = world.create_now(&mut One(Some(at(1.0))))?;
    world.destroy_now(first)?;
    assert_eq!(position_of(&world, first), Err(EcsError::Stale));
    assert!(!world.contains(first));
    // The index comes back with the next generation: the old handle stays stale.
    let second = world.create_now(&mut One(Some(at(2.0))))?;
    assert_eq!(second.raw().index(), first.raw().index());
    assert_ne!(second, first);
    assert_eq!(position_of(&world, first), Err(EcsError::Stale));
    assert_eq!(position_of(&world, second)?, at(2.0));
    assert_eq!(world.destroy_now(first), Err(EcsError::Stale));
    Ok(())
}

#[test]
fn dangling_reference_is_always_stale() -> Outcome {
    let world = test_world()?;
    assert_eq!(EntityHandle::DANGLING.raw().index(), u32::MAX);
    assert_eq!(EntityHandle::DANGLING.raw().generation().get(), 1);
    assert_eq!(
        position_of(&world, EntityHandle::DANGLING),
        Err(EcsError::Stale)
    );
    assert_eq!(world.place(EntityHandle::DANGLING), Err(EcsError::Stale));
    assert_eq!(size_of::<EntityHandle>(), 8);
    assert_eq!(size_of::<Option<EntityHandle>>(), 8);
    Ok(())
}

/// Reserves 8 handles, creates 3 of them and cancels the others: what two identical runs see.
fn reservation_run() -> Result<(Vec<EntityHandle>, World), EcsError> {
    let mut world = World::new(&test_types()?, &rules())?;
    let early = world.create_now(&mut Nothing)?;
    world.destroy_now(early)?;
    let mut handles = [EntityHandle::DANGLING; 8];
    world.reserve_entities(&mut handles)?;
    for (rank, handle) in handles.iter().take(3).enumerate() {
        let value = f32::from(u8::try_from(rank).map_err(|_| EcsError::Full)?);
        world.create_reserved_now(*handle, &mut One(Some(at(value))))?;
    }
    Ok((handles.to_vec(), world))
}

#[test]
fn reserved_handles_same_in_two_runs_and_read_reserved() -> Outcome {
    let (first, mut world) = reservation_run()?;
    let (second, _) = reservation_run()?;
    assert_eq!(first, second);
    // The free index first, then the end of the table.
    assert_eq!(first.first().map(|handle| handle.raw().index()), Some(0));
    let pending = *first.get(5).ok_or("eight handles")?;
    assert_eq!(position_of(&world, pending), Err(EcsError::Reserved));
    assert_eq!(world.status()?.reserved, 5);
    assert_eq!(world.status()?.entities, 3);
    // Cancelled: given back with a new generation; a kept handle reads stale.
    assert_eq!(world.cancel_reserved(&first)?, 5);
    assert_eq!(position_of(&world, pending), Err(EcsError::Stale));
    assert_eq!(world.status()?.reserved, 0);
    let created = *first.first().ok_or("eight handles")?;
    assert_eq!(position_of(&world, created)?, at(0.0));
    // A handle not reserved cannot be created into.
    assert_eq!(
        world.create_reserved_now(created, &mut Nothing),
        Err(EcsError::Stale)
    );
    Ok(())
}

#[test]
fn insert_remove_move_between_archetypes_keep_values() -> Outcome {
    let mut world = test_world()?;
    let entities: Vec<EntityHandle> = (0..10_u8)
        .map(|value| world.create_now(&mut One(Some(at(f32::from(value))))))
        .collect::<Result<_, _>>()?;
    let moved = *entities.get(3).ok_or("ten entities")?;
    world.insert_now(
        moved,
        Velocity {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        },
    )?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    assert!(world.has(moved, velocity)?);
    // Every entity keeps its own position, the moved one and those that took a row.
    for (value, entity) in (0_u8..).zip(&entities) {
        assert_eq!(position_of(&world, *entity)?, at(f32::from(value)));
    }
    let read = world.read_reflected(moved, velocity)?;
    assert_eq!(
        value_as::<Velocity>(&*read).copied(),
        Some(Velocity {
            x: 1.0,
            y: 2.0,
            z: 3.0
        })
    );
    drop(read);
    world.remove_now(moved, velocity)?;
    assert!(!world.has(moved, velocity)?);
    assert_eq!(
        world.remove_now(moved, velocity),
        Err(EcsError::NoComponent)
    );
    for (value, entity) in (0_u8..).zip(&entities) {
        assert_eq!(position_of(&world, *entity)?, at(f32::from(value)));
    }
    // A marker without a column is only in the archetype.
    world.insert_now(moved, Frozen)?;
    let frozen = world.types().key_of::<Frozen>().ok_or("frozen")?;
    assert!(world.has(moved, frozen)?);
    assert!(world.read_reflected(moved, frozen).is_ok());
    // A replaced value stays in place.
    world.insert_now(moved, at(42.0))?;
    assert_eq!(position_of(&world, moved)?, at(42.0));
    Ok(())
}

#[test]
fn reflected_values_converted_and_bounds_checked() -> Outcome {
    let mut world = test_world()?;
    let position = at(5.0);
    let mood = Mood { level: 0.5 };
    let entity = world.create_now(&mut ReflectedValues(&[
        (<Position as t3dd_ecs::Component>::DECL, &position),
        (<Mood as t3dd_ecs::Component>::DECL, &mood),
    ]))?;
    assert_eq!(position_of(&world, entity)?, position);
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    // A value of another type is refused, and nothing changes.
    assert!(world.insert_reflected(entity, velocity, &position).is_err());
    assert!(!world.has(entity, velocity)?);
    world.insert_reflected(
        entity,
        velocity,
        &Velocity {
            x: 1.0,
            y: 0.0,
            z: 0.0,
        },
    )?;
    assert!(world.has(entity, velocity)?);
    Ok(())
}

#[test]
fn bundle_refuses_a_type_twice_and_a_type_of_another_world() -> Outcome {
    let mut world = test_world()?;
    let mut twice = Two(Some(at(1.0)), Some(at(2.0)));
    assert_eq!(
        world.create_now(&mut twice),
        Err(EcsError::DuplicateComponent)
    );
    let mut foreign = One(Some(crate::support::Wind { speed: 1.0 }));
    assert_eq!(world.create_now(&mut foreign), Err(EcsError::UnknownType));
    assert_eq!(world.status()?.entities, 0);
    Ok(())
}

#[test]
fn table_full_at_the_maximum() -> Outcome {
    let mut rules = rules();
    rules.entity_max = 1024;
    let mut world = World::new(&test_types()?, &rules)?;
    for _ in 0..1024 {
        world.create_now(&mut Nothing)?;
    }
    assert_eq!(world.create_now(&mut Nothing), Err(EcsError::Full));
    Ok(())
}
