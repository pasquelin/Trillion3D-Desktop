//! The shares of the storage (form B, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9) and the trials of §10 taken
//! up as tests: stores behind an erased form found again by their type; a store written by
//! its one writer while another is read by two readers, at once; the chunks of a written
//! column paired with those of a read column, spread over threads; tasks `'static` on threads
//! that only receive their share; every borrow in conflict refused at once, never waited for.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use t3dd_base::test_support::{Lift, Outcome};

use t3dd_base::StableId;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::{BlockIndex, EcsError, EntityHandle, StableIdentity, StorageShare, World};

use crate::support::{
    Gauge, Position, Two, Velocity, at, reflected, rules_with_chunk, test_types, test_world,
    type_key,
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
    probe
        .layouts()?
        .blocks(archetype, &mut |block, rows| blocks.push((block, rows)))?;
    drop(probe);
    assert_eq!(blocks.len(), 4);
    // Four persistent workers that only receive `'static` tasks: each owns its share.
    let workers: Vec<_> = blocks
        .iter()
        .map(|&(block, _)| {
            let share = binding.share();
            thread::spawn(move || -> Result<usize, EcsError> {
                let positions = share.read_store(position)?;
                let velocities = share.read_store(velocity)?;
                // Out of a step, the version of the boundary: 0 in a world that never stepped.
                let mut written =
                    positions.block_mut::<Position>(archetype, block, WorldVersion(0))?;
                let read = velocities.block::<Velocity>(archetype, block)?;
                let mut rows = 0;
                for (place, speed) in written.iter_mut().zip(read.iter()) {
                    place.x += speed.x;
                    place.y += speed.y;
                    place.z += speed.z;
                    rows += 1;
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
            reflected::<Position>(&world, *entity)?,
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
    let written = store.block_mut::<Position>(archetype, BlockIndex(0), WorldVersion(0))?;
    // A second writer of the chunk, and a reader of it: refused at once.
    let again = other.read_store(position)?;
    assert!(matches!(
        again.block_mut::<Position>(archetype, BlockIndex(0), WorldVersion(0)),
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
    let (world, entities) = moving_world(200)?;
    let last = *entities.last().ok_or("entities")?;
    let place = world.place(last)?;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    assert_eq!(share.layouts()?.rows(place.archetype)?, 200);
    assert_eq!(
        share
            .layouts()?
            .entity_at(place.archetype, place.block, place.row_in_block)?,
        last
    );
    // A row past the end of its chunk (128 rows) is no row, never the first of the next.
    assert_eq!(
        share
            .layouts()?
            .entity_at(place.archetype, BlockIndex(0), 128),
        Err(EcsError::NoSuchRow)
    );
    Ok(())
}

#[test]
fn share_that_comes_during_a_change_never_breaks_it() -> Outcome {
    let (mut world, entities) = moving_world(300)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let stop = Arc::new(AtomicBool::new(false));
    // The borrows of the reader that passed, and those refused.
    let reads = Arc::new([AtomicU32::new(0), AtomicU32::new(0)]);
    let reader = {
        let stop = Arc::clone(&stop);
        let reads = Arc::clone(&reads);
        thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let outcome = share.read_store(position).map(drop);
                let at = usize::from(outcome.is_err());
                if let Some(count) = reads.get(at) {
                    count.fetch_add(1, Ordering::Relaxed);
                }
                if let Ok(layouts) = share.layouts() {
                    drop(layouts);
                }
            }
            share
        })
    };
    // Raised as it falls, a change that fails included: the reader ends.
    let stopping = Lift::releasing(&stop);
    // Changes while the share comes and goes: each goes to its end, or refuses before it
    // starts; never half done. The run goes on until each side has passed and been refused.
    let (mut done, mut refused) = (0_u32, 0_u32);
    let read = |at: usize| {
        reads
            .get(at)
            .map_or(0, |count| count.load(Ordering::Relaxed))
    };
    let mut round = 0_usize;
    while round < 2000 || done == 0 || refused == 0 || read(0) == 0 || read(1) == 0 {
        if round > 2_000_000 {
            break;
        }
        let Some(&entity) = entities.get(round % entities.len()) else {
            continue;
        };
        let changed = if round.is_multiple_of(2) {
            world.insert_now(entity, Gauge(1))
        } else {
            world.remove_now(entity, type_key::<Gauge>(&world)?)
        };
        round += 1;
        match changed {
            Ok(()) => done += 1,
            Err(EcsError::Busy) => refused += 1,
            Err(EcsError::NoComponent) => {}
            Err(other) => return Err(other.into()),
        }
    }
    drop(stopping);
    let share = reader.join().map_err(|_| "the reader panicked")?;
    assert!(done > 0, "no change passed");
    assert!(refused > 0, "no change refused");
    assert!(read(0) > 0, "no borrow passed");
    assert!(read(1) > 0, "no borrow refused");
    // Every entity kept its values, and the rows of the archetypes count the entities.
    for (rank, entity) in (0_u16..).zip(&entities) {
        assert_eq!(reflected::<Position>(&world, *entity)?, at(f32::from(rank)));
    }
    let layouts = share.layouts()?;
    let mut rows = 0;
    for entity in &entities {
        let place = world.place(*entity)?;
        assert_eq!(
            layouts.entity_at(place.archetype, place.block, place.row_in_block)?,
            *entity
        );
        rows += 1;
    }
    assert_eq!(rows, world.status()?.entities);
    drop(layouts);
    drop(share);
    drop(binding);
    Ok(())
}

#[test]
fn identities_written_by_the_world_only() -> Outcome {
    let mut world = test_world()?;
    let entity = world.create_now(&mut Two(
        Some(at(1.0)),
        Some(StableIdentity(StableId::from_parts(2, 1))),
    ))?;
    let archetype = world.place(entity)?.archetype;
    let stable = world.types().key_of::<StableIdentity>().ok_or("identity")?;
    let mut binding = world.storage_binding()?;
    let share = binding.share();
    let store = share.read_store(stable)?;
    assert!(matches!(
        store.block_mut::<StableIdentity>(archetype, BlockIndex(0), WorldVersion(0)),
        Err(EcsError::WrongType)
    ));
    let read = store.block::<StableIdentity>(archetype, BlockIndex(0))?;
    assert_eq!(
        read.first().copied(),
        Some(StableIdentity(StableId::from_parts(2, 1)))
    );
    Ok(())
}
