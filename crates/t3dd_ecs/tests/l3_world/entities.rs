//! The handles of the entities, their reservation in advance, and the immediate changes.

use std::sync::{Arc, Mutex};

use t3dd_ecs::{
    AppliedFrom, Component, EcsError, EntityHandle, ReflectedValues, ReplicationGroup,
    StructureKind, StructureObserver, StructureRecord, World,
};
use t3dd_reflect::{ReflectError, value_as};

use crate::support::{
    Follows, Frozen, Gauge, Holds, Leash, Mood, Nothing, One, Outcome, Position, Two, Velocity, at,
    position_of, rules, test_types, test_world,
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
    for (rank, handle) in (0_u8..).zip(handles.iter().take(3)) {
        world.create_reserved_now(*handle, &mut One(Some(at(f32::from(rank)))))?;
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

/// The value of the type `T` of `entity`, read through the reflection.
fn read<T: Component + Copy>(world: &World, entity: EntityHandle) -> Result<T, EcsError> {
    let key = world.types().key_of::<T>().ok_or(EcsError::UnknownType)?;
    let value = world.read_reflected(entity, key)?;
    value_as::<T>(&*value).copied().ok_or(EcsError::WrongType)
}

#[test]
fn reflected_values_converted_and_bounds_checked() -> Outcome {
    let mut world = test_world()?;
    let position = at(5.0);
    let mood = Mood { level: 0.5 };
    // A gauge given as the carrier of its kind (a `u32`): converted.
    let entity = world.create_now(&mut ReflectedValues(&[
        (Position::DECL, &position),
        (Mood::DECL, &mood),
        (Gauge::DECL, &40_u32),
    ]))?;
    assert_eq!(position_of(&world, entity)?, position);
    assert_eq!(read::<Gauge>(&world, entity)?, Gauge(40));
    // A group of replication given as its `u32`: converted.
    let group = world.types().key_of::<ReplicationGroup>().ok_or("group")?;
    world.insert_reflected(entity, group, &7_u32)?;
    assert_eq!(
        read::<ReplicationGroup>(&world, entity)?,
        ReplicationGroup(7)
    );
    // Out of the bounds of its field: refused, the value kept.
    let gauge = world.types().key_of::<Gauge>().ok_or("gauge")?;
    assert_eq!(
        world.insert_reflected(entity, gauge, &101_u32),
        Err(EcsError::Reflect(ReflectError::OutOfRange))
    );
    assert_eq!(read::<Gauge>(&world, entity)?, Gauge(40));
    // A value of another type is refused, and nothing changes.
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    assert_eq!(
        world.insert_reflected(entity, velocity, &position),
        Err(EcsError::Reflect(ReflectError::TypeMismatch))
    );
    assert!(!world.has(entity, velocity)?);
    Ok(())
}

#[test]
fn refused_creation_leaves_the_world_as_it_was() -> Outcome {
    let mut world = test_world()?;
    let gauge = world.types().key_of::<Gauge>().ok_or("gauge")?;
    // The second value is out of its bounds: nothing is created, no row is taken.
    let refused = world.create_now(&mut ReflectedValues(&[
        (Position::DECL, &at(1.0)),
        (Gauge::DECL, &Gauge(101)),
    ]));
    assert_eq!(refused, Err(EcsError::Reflect(ReflectError::OutOfRange)));
    assert_eq!(world.status()?.entities, 0);
    let entity = world.create_now(&mut ReflectedValues(&[
        (Position::DECL, &at(2.0)),
        (Gauge::DECL, &Gauge(5)),
    ]))?;
    let place = world.place(entity)?;
    assert_eq!(place.rank, 0);
    assert_eq!(position_of(&world, entity)?, at(2.0));
    assert!(world.has(entity, gauge)?);
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    assert_eq!(share.layouts()?.rows(place.archetype)?, 1);
    // A store borrowed by a share: the creation that needs it refuses before any change, the
    // other column of the bundle untouched.
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    let held = share.read_store(velocity)?;
    let busy = world.create_now(&mut Two(
        Some(at(3.0)),
        Some(Velocity {
            x: 1.0,
            y: 1.0,
            z: 1.0,
        }),
    ));
    assert_eq!(busy, Err(EcsError::Busy));
    drop(held);
    assert_eq!(world.status()?.entities, 1);
    let both = world.create_now(&mut Two(
        Some(at(4.0)),
        Some(Velocity {
            x: 1.0,
            y: 1.0,
            z: 1.0,
        }),
    ))?;
    assert_eq!(world.place(both)?.rank, 0);
    assert_eq!(position_of(&world, both)?, at(4.0));
    drop(share);
    drop(binding);
    Ok(())
}

#[test]
fn refused_insertion_makes_no_archetype() -> Outcome {
    let mut world = test_world()?;
    let entity = world.create_now(&mut One(Some(at(1.0))))?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let archetypes = world.status()?.archetypes;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let held = share.read_store(position)?;
    // The new archetype would hold the column read: refused before the graph makes it.
    assert_eq!(
        world.insert_now(entity, Velocity::default()),
        Err(EcsError::Busy)
    );
    assert_eq!(world.status()?.archetypes, archetypes);
    drop(held);
    drop(share);
    drop(binding);
    world.insert_now(entity, Velocity::default())?;
    assert_eq!(world.status()?.archetypes, archetypes + 1);
    world.insert_now(entity, Gauge(3))?;
    assert_eq!(world.status()?.archetypes, archetypes + 2);
    assert_eq!(position_of(&world, entity)?, at(1.0));
    Ok(())
}

#[test]
fn cascade_refused_whole_when_one_of_its_stores_is_read() -> Outcome {
    let mut world = test_world()?;
    let follows = world.types().key_of::<Follows>().ok_or("follows")?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    let leader = world.create_now(&mut One(Some(at(0.0))))?;
    let mut followers = Vec::new();
    for rank in 0..4_u8 {
        let follower = if rank == 3 {
            // The last of the cascade holds a velocity, read by a share.
            world.create_now(&mut Two(Some(at(1.0)), Some(Velocity::default())))?
        } else {
            world.create_now(&mut One(Some(at(1.0))))?
        };
        world.relate_now(follows, follower, leader, &Follows)?;
        followers.push(follower);
    }
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let held = share.read_store(velocity)?;
    // Refused before it starts: nothing is destroyed, not even the leader.
    assert_eq!(world.destroy_now(leader), Err(EcsError::Busy));
    assert!(world.contains(leader));
    assert!(followers.iter().all(|follower| world.contains(*follower)));
    assert_eq!(world.status()?.links, 4);
    drop(held);
    drop(share);
    drop(binding);
    world.destroy_now(leader)?;
    assert_eq!(world.status()?.entities, 0);
    Ok(())
}

/// An observer that, at the destruction of `trigger`, destroys `also`: what an observer of a
/// hierarchy does to the children.
struct DestroysAlso {
    trigger: EntityHandle,
    also: EntityHandle,
}

impl StructureObserver for DestroysAlso {
    fn applied(&mut self, world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        let triggered = records.iter().any(|record| {
            record.kind() == StructureKind::Destroy && record.entity() == self.trigger
        });
        if triggered && world.contains(self.also) {
            assert_eq!(world.destroy_now(self.also), Ok(()));
        }
    }
}

#[test]
fn observer_that_destroys_during_a_cascade_loses_no_source() -> Outcome {
    let mut world = test_world()?;
    let follows = world.types().key_of::<Follows>().ok_or("follows")?;
    let leader = world.create_now(&mut Nothing)?;
    let followers: Vec<EntityHandle> = (0..4)
        .map(|_| world.create_now(&mut Nothing))
        .collect::<Result<_, _>>()?;
    for follower in &followers {
        world.relate_now(follows, *follower, leader, &Follows)?;
    }
    let child = world.create_now(&mut Nothing)?;
    world.add_structure_observer(Box::new(DestroysAlso {
        trigger: *followers.first().ok_or("followers")?,
        also: child,
    }));
    world.destroy_now(leader)?;
    assert!(!world.contains(leader));
    assert!(!world.contains(child));
    for follower in &followers {
        assert!(!world.contains(*follower), "a source left alive");
    }
    assert_eq!(world.status()?.entities, 0);
    Ok(())
}

/// An observer that copies every record it receives.
struct CopiesRecords(Arc<Mutex<Vec<StructureRecord>>>);

impl StructureObserver for CopiesRecords {
    fn applied(&mut self, _world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        if let Ok(mut copied) = self.0.lock() {
            copied.extend_from_slice(records);
        }
    }
}

#[test]
fn destruction_records_the_links_it_undoes() -> Outcome {
    let mut world = test_world()?;
    let holds = world.types().key_of::<Holds>().ok_or("holds")?;
    let leash = world.types().key_of::<Leash>().ok_or("leash")?;
    let doomed = world.create_now(&mut Nothing)?;
    let holder = world.create_now(&mut Nothing)?;
    let walker = world.create_now(&mut Nothing)?;
    let held = world.create_now(&mut Nothing)?;
    let led = world.create_now(&mut Nothing)?;
    world.relate_now(holds, holder, doomed, &Holds)?;
    world.relate_now(leash, walker, doomed, &Leash)?;
    world.relate_now(holds, doomed, held, &Holds)?;
    world.relate_now(leash, doomed, led, &Leash)?;
    let copied = Arc::new(Mutex::new(Vec::new()));
    world.add_structure_observer(Box::new(CopiesRecords(Arc::clone(&copied))));
    world.destroy_now(doomed)?;
    let records = copied.lock().map_err(|_| "poisoned")?.clone();
    let seen: Vec<(StructureKind, EntityHandle)> = records
        .iter()
        .map(|record| (record.kind(), record.entity()))
        .collect();
    // The destruction, then each pair undone: its source and type, then its target. First
    // every pair the entity is the source of, type by type in the order of their names
    // (`test.holds`, then `test.leash`); then, type by type, those that target it.
    assert_eq!(
        seen,
        [
            (StructureKind::Destroy, doomed),
            (StructureKind::Unrelate, doomed),
            (StructureKind::LinkTarget, held),
            (StructureKind::Unrelate, doomed),
            (StructureKind::LinkTarget, led),
            (StructureKind::Unrelate, holder),
            (StructureKind::LinkTarget, doomed),
            (StructureKind::Unrelate, walker),
            (StructureKind::LinkTarget, doomed),
        ]
    );
    let keys: Vec<_> = records.iter().map(StructureRecord::key).collect();
    assert_eq!(
        keys,
        [
            None,
            Some(holds),
            Some(holds),
            Some(leash),
            Some(leash),
            Some(holds),
            Some(holds),
            Some(leash),
            Some(leash)
        ]
    );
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
