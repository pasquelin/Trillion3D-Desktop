//! The marks of the changes (docs/design/ecs.md §3.6, §12): a read marks nothing, a write that
//! changes nothing marks nothing, a tracked slice marks only the rows that change, rows
//! switched off are neither read nor marked; a chunk written far from its epoch rebases
//! without losing a change, and a chunk never written is never touched.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{Enabled, QueryState};
use t3dd_ecs::{ComponentKey, EcsError, EntityHandle, World};

use crate::support::{Bundle, Moving, Outcome, Position, Velocity, executed, step, world};

/// The rows of the type of `key` changed after `since`.
fn changed(world: &World, key: ComponentKey, since: u64) -> Result<u64, EcsError> {
    Ok(world
        .changed_rows(key, WorldVersion(since))
        .for_each(&mut |_, _| {})?
        .rows_read)
}

/// A world of `count` entities with a position and a velocity, those of an even rank moving
/// at 1, the others still, made out of a step at version 0; then a step opened at 10.
fn moving_world(count: u16) -> Result<World, EcsError> {
    let mut world = world(4096)?;
    for rank in 0..count {
        let speed = if rank % 2 == 0 { 1.0 } else { 0.0 };
        world.create_now(&mut Bundle::at(f32::from(rank)).velocity(speed))?;
    }
    world.open_step(step(10, 4))?;
    world.enter_node(WorldVersion(12))?;
    Ok(world)
}

#[test]
fn a_read_marks_nothing() -> Outcome {
    let mut world = moving_world(200)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let before = world.type_version(position)?;
    let mut state = QueryState::<&mut Position>::new(world.types())?;
    let mut sum = 0.0;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|row| sum += row.x)?;
    assert!(sum > 0.0);
    // Equal values written by `set_if_changed`: nothing marked either.
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|mut row| {
            let same = *row;
            assert!(!row.set_if_changed(same));
        })?;
    assert_eq!(world.type_version(position)?, before);
    assert_eq!(changed(&world, position, 11)?, 0);
    // A value that differs: its row only, and the version of the type, once.
    let mut first = true;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|mut row| {
            if first {
                let moved = Position { x: -1.0, ..*row };
                assert!(row.set_if_changed(moved));
                first = false;
            }
        })?;
    assert_eq!(changed(&world, position, 11)?, 1);
    assert_eq!(world.type_version(position)?, WorldVersion(12));
    Ok(())
}

#[test]
fn a_tracked_slice_marks_only_the_rows_that_change() -> Outcome {
    let mut world = moving_world(1000)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let velocity = world.types().key_of::<Velocity>().ok_or("velocity")?;
    let mut integrate = QueryState::<(&mut Position, &Velocity)>::new(world.types())?;
    world
        .query(&mut integrate, WorldVersion(0))?
        .for_each_chunk(|view| {
            let (mut positions, velocities) = view.split();
            positions.write_tracked_with(velocities, |position, velocity| Position {
                x: position.x + velocity.x,
                ..*position
            });
        })?;
    // Half the bodies move: half the rows marked, the still ones not.
    assert_eq!(changed(&world, position, 11)?, 500);
    // The same values written back: nothing more, and no version raised.
    let mut still = QueryState::<&mut Velocity>::new(world.types())?;
    let before = world.type_version(velocity)?;
    world
        .query(&mut still, WorldVersion(0))?
        .for_each_chunk(|view| view.split().write_tracked(|row| *row))?;
    assert_eq!(world.type_version(velocity)?, before);
    assert_eq!(changed(&world, velocity, 11)?, 0);
    // A type marked by chunk: one row that changes marks its chunk, every row of it read as
    // changed by a reader that filters; every chunk holds a moving body here.
    world
        .query(&mut still, WorldVersion(0))?
        .for_each_chunk(|view| {
            view.split().write_tracked(|row| {
                if row.x > 0.5 {
                    Velocity { y: 1.0, ..*row }
                } else {
                    *row
                }
            });
        })?;
    assert_eq!(changed(&world, velocity, 11)?, 1000);
    Ok(())
}

#[test]
fn rows_switched_off_are_neither_read_nor_marked() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let moving = world.types().key_of::<Moving>().ok_or("moving")?;
    let mut on = Vec::new();
    for rank in 0..300_u16 {
        let entity = world.create_now(&mut Bundle::at(f32::from(rank)).moving())?;
        if rank % 3 == 0 {
            world.set_enabled_now(entity, moving, false)?;
        } else {
            on.push(entity);
        }
    }
    world.open_step(step(10, 4))?;
    world.enter_node(WorldVersion(12))?;
    // A switch set to the state it has marks nothing.
    let before = world.type_version(moving)?;
    assert!(!world.set_enabled_now(*on.first().ok_or("on")?, moving, true)?);
    assert_eq!(world.type_version(moving)?, before);
    let mut state = QueryState::<&mut Position, Enabled<Moving>>::new(world.types())?;
    let mut seen: Vec<EntityHandle> = Vec::new();
    let mut runs = 0;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each_run(|view| {
            runs += 1;
            seen.extend_from_slice(view.entities());
            for row in view.split().write_all() {
                row.y += 1.0;
            }
        })?;
    // One run per suite of rows switched on: two rows on, one off.
    assert_eq!(seen, on);
    assert_eq!(runs, 100);
    assert_eq!(changed(&world, position, 11)?, 200);
    Ok(())
}

#[test]
fn a_raw_slice_marks_its_whole_chunk() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    let mut first = None;
    for rank in 0..300_u16 {
        let entity = world.create_now(&mut Bundle::at(f32::from(rank)))?;
        first.get_or_insert(entity);
    }
    let place = world.place(first.ok_or("first")?)?;
    {
        let mut binding = world.storage_binding()?;
        let share = binding.share();
        let store = share.read_store(position)?;
        let mut rows =
            store.block_mut::<Position>(place.archetype, place.block, WorldVersion(5))?;
        if let Some(row) = rows.first_mut() {
            row.z = 9.0;
        }
    }
    // Every row of the chunk, written whole; the other chunks not.
    let chunk_rows = changed(&world, position, 4)?;
    assert!((64..300).contains(&chunk_rows), "{chunk_rows}");
    assert_eq!(world.type_version(position)?, WorldVersion(5));
    Ok(())
}

#[test]
fn a_rebase_loses_no_change_and_touches_no_chunk_unwritten() -> Outcome {
    let mut world = world(4096)?;
    let position = world.types().key_of::<Position>().ok_or("position")?;
    for rank in 0..1024_u16 {
        world.create_now(&mut Bundle::at(f32::from(rank)))?;
    }
    let mut state = QueryState::<&mut Position>::new(world.types())?;
    let chunks = state.plan_world(&world)?.blocks;
    assert!(chunks >= 4, "{chunks} chunks");
    // Forty steps of a million versions each, 2²⁹ versions apart: the chunks written pass
    // 2³² versions from their epoch several times over, and rebase.
    let mut previous = 0_u64;
    for round in 0..40_u64 {
        let base = 10 + round * (1 << 29);
        world.open_step(step(base, 1_000_000))?;
        world.enter_node(WorldVersion(base + 1))?;
        let mut walked = 0;
        world
            .query(&mut state, WorldVersion(0))?
            .for_each_chunk(|view| {
                // Only the first half of the chunks is written.
                if walked < chunks / 2 {
                    view.split().write_tracked(|row| Position {
                        x: row.x + 1.0,
                        ..*row
                    });
                }
                walked += 1;
            })?;
        world.written_in(step(base, 1_000_000), &executed(4, &[]));
        // No change lost: the reader of the last step, and a reader of the step before.
        let written = changed(&world, position, base)?;
        assert_eq!(written, 512, "round {round}");
        assert_eq!(changed(&world, position, previous)?, 512, "round {round}");
        assert_eq!(changed(&world, position, base + 1)?, 0, "round {round}");
        previous = base;
    }
    // The chunks never written read as never written, whatever the reader.
    assert_eq!(changed(&world, position, 0)?, 512);
    Ok(())
}
