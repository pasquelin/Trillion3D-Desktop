//! The shares of the storage (form B, docs/design/ecs.md §3.9) and the trials of §10 taken
//! up as tests: stores behind an erased form found again by their type; a store written by
//! its one writer while another is read by two readers, at once; the chunks of a written
//! column paired with those of a read column, spread over threads; tasks `'static` on threads
//! that only receive their share; every borrow in conflict refused at once, never waited for.

use std::thread;

use t3dd_ecs::{BlockIndex, EcsError, EntityHandle, StorageShare, World};

use crate::support::{
    Outcome, Position, Two, Velocity, at, position_of, rules_with_chunk, test_types,
};

/// A world of `count` entities with a position and a velocity, in chunks of 128 rows.
fn moving_world(count: u16) -> Result<(World, Vec<EntityHandle>), EcsError> {
    // Chunks of one page (4 KiB) of 24-byte rows: 128 rows each.
    let mut world = World::new(&test_types()?, &rules_with_chunk(1024, 64))?;
    let entities = (0..count)
        .map(|rank| {
            let value = f32::from(rank);
            world.create_now(&mut Two(
                Some(at(value)),
                Some(Velocity {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                }),
            ))
        })
        .collect::<Result<_, _>>()?;
    Ok((world, entities))
}

#[test]
fn shares_counted_and_released_with_their_holders() -> Outcome {
    let (world, _) = moving_world(10)?;
    assert_eq!(world.status()?.storage_shares, 0);
    assert_eq!(world.status()?.storage_binding_open, 0);
    let mut binding = world.storage_binding()?;
    assert_eq!(binding.world(), world.id());
    assert_eq!(world.status()?.storage_binding_open, 1);
    let shares: Vec<StorageShare> = (0..3).map(|_| binding.share()).collect();
    assert_eq!(world.status()?.storage_shares, 3);
    drop(binding);
    assert_eq!(world.status()?.storage_binding_open, 0);
    assert!(shares.iter().all(|share| share.world() == world.id()));
    drop(shares);
    assert_eq!(world.status()?.storage_shares, 0);
    Ok(())
}

#[test]
fn tasks_write_their_chunks_and_read_another_store_at_once() -> Outcome {
    let (world, entities) = moving_world(512)?;
    let types = world.types().clone();
    let position = types.key_of::<Position>().ok_or("position")?;
    let velocity = types.key_of::<Velocity>().ok_or("velocity")?;
    let archetype = world.place(*entities.first().ok_or("entities")?)?.archetype;
    let mut binding = world.storage_binding()?;
    let mut blocks = Vec::new();
    let probe = binding.share();
    probe.blocks(archetype, &mut |block, rows| blocks.push((block, rows)))?;
    drop(probe);
    assert_eq!(blocks.len(), 4);
    // Four persistent workers that only receive `'static` tasks: each owns its share.
    let workers: Vec<_> = blocks
        .chunks(1)
        .map(|mine| {
            let share = binding.share();
            let mine = mine.to_vec();
            thread::spawn(move || -> Result<usize, EcsError> {
                let positions = share.read_store(position)?;
                let velocities = share.read_store(velocity)?;
                let mut rows = 0;
                for (block, _) in &mine {
                    let mut written = positions.block_mut::<Position>(archetype, *block)?;
                    let read = velocities.block::<Velocity>(archetype, *block)?;
                    for (place, speed) in written.iter_mut().zip(read.iter()) {
                        place.x += speed.x;
                        place.y += speed.y;
                        place.z += speed.z;
                        rows += 1;
                    }
                }
                Ok(rows)
            })
        })
        .collect();
    let mut rows = 0;
    for worker in workers {
        rows += worker.join().map_err(|_| "a worker panicked")??;
    }
    drop(binding);
    assert_eq!(rows, 512);
    for (rank, entity) in (0_u16..).zip(&entities) {
        let value = f32::from(rank);
        assert_eq!(
            position_of(&world, *entity)?,
            Position {
                x: value + 1.0,
                y: value + 2.0,
                z: value + 3.0,
            }
        );
    }
    assert_eq!(world.status()?.storage_shares, 0);
    Ok(())
}

#[test]
fn conflicting_borrows_refused_without_waiting() -> Outcome {
    let (mut world, entities) = moving_world(200)?;
    let types = world.types().clone();
    let position = types.key_of::<Position>().ok_or("position")?;
    let first = *entities.first().ok_or("entities")?;
    let archetype = world.place(first)?.archetype;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let other = binding.share();
    let store = share.read_store(position)?;
    let written = store.block_mut::<Position>(archetype, BlockIndex(0))?;
    // A second writer of the chunk, and a reader of it: refused at once.
    let again = other.read_store(position)?;
    assert!(matches!(
        again.block_mut::<Position>(archetype, BlockIndex(0)),
        Err(EcsError::Busy)
    ));
    assert!(matches!(
        again.block::<Position>(archetype, BlockIndex(0)),
        Err(EcsError::Busy)
    ));
    // Another chunk of the same column is free.
    assert!(again.block::<Position>(archetype, BlockIndex(1)).is_ok());
    // The wrong type for the store is refused.
    assert!(matches!(
        again.block::<Velocity>(archetype, BlockIndex(0)),
        Err(EcsError::WrongType)
    ));
    drop(written);
    drop(again);
    // A change of structure while a store is read: refused, nothing changed.
    let entities_before = world.status()?.entities;
    assert_eq!(world.destroy_now(first), Err(EcsError::Busy));
    assert_eq!(
        world.create_now(&mut Two(Some(at(1.0)), Some(Velocity::default()))),
        Err(EcsError::Busy)
    );
    assert_eq!(world.status()?.entities, entities_before);
    drop(store);
    drop(share);
    drop(other);
    drop(binding);
    world.destroy_now(first)?;
    Ok(())
}

#[test]
fn shares_read_rows_and_entities() -> Outcome {
    let (world, entities) = moving_world(70)?;
    let last = *entities.last().ok_or("entities")?;
    let place = world.place(last)?;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    assert_eq!(share.rows(place.archetype)?, 70);
    assert_eq!(
        share.entity_at(place.archetype, place.block, place.row_in_block)?,
        last
    );
    Ok(())
}
